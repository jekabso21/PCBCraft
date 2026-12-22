//! Every action in the app is a named command: the toolbars, menus, command palette,
//! keyboard shortcuts and the script console all go through this one registry.

use macroquad::prelude::KeyCode;

pub struct Cmd {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub key: &'static str,
    pub group: &'static str,
    pub pro: bool,
}

macro_rules! c {
    ($id:expr, $t:expr, $d:expr, $k:expr, $g:expr) => {
        Cmd { id: $id, title: $t, desc: $d, key: $k, group: $g, pro: false }
    };
    ($id:expr, $t:expr, $d:expr, $k:expr, $g:expr, pro) => {
        Cmd { id: $id, title: $t, desc: $d, key: $k, group: $g, pro: true }
    };
}

pub static COMMANDS: &[Cmd] = &[
    c!("file.home", "Go to project dashboard", "Close the editor and show all projects and templates.", "", "Project"),
    c!("file.new", "New project…", "Start a guided project setup with templates and recommended settings.", "Ctrl+N", "Project"),
    c!("file.save", "Save project", "Save to your projects folder. Autosave also runs in the background.", "Ctrl+S", "Project"),
    c!("file.version", "Save a version", "Keep a named snapshot you can compare with or go back to later.", "Ctrl+Shift+S", "Project"),
    c!("file.export_project", "Export project file", "Write a copy of the project to the exports folder to share or back up.", "", "Project"),
    c!("file.import", "Import project file…", "Open a CADCraft project file or a KiCad project from any folder.", "Ctrl+O", "Project"),
    c!("file.import_kicad", "Import KiCad project…", "Turn a whole KiCad project (schematic sheets and board) into a CADCraft project. The KiCad files are only read.", "", "Project"),
    c!("edit.undo", "Undo", "Step back one change. Every edit can be undone.", "Ctrl+Z", "Edit"),
    c!("edit.redo", "Redo", "Re-apply the change you undid.", "Ctrl+Y", "Edit"),
    c!("edit.delete", "Delete selection", "Remove the selected items.", "Delete", "Edit"),
    c!("edit.select_all", "Select all", "Select everything in the current editor.", "Ctrl+A", "Edit"),
    c!("edit.rotate", "Rotate", "Turn the selected parts (or the part you are placing) by 90°.", "R", "Edit"),
    c!("edit.mirror", "Mirror / flip side", "Schematic: mirror the symbol. Board: move the part to the other side of the board.", "F", "Edit"),
    c!("edit.duplicate", "Duplicate", "Copy the selected parts next to the originals.", "Ctrl+D", "Edit"),
    c!("edit.escape", "Cancel / back to select", "Stop the current tool and go back to selecting.", "Escape", "Edit"),
    c!("view.sch", "Open schematic", "The circuit diagram: what connects to what.", "Alt+1", "View"),
    c!("view.pcb", "Open board", "The physical board: where parts sit and how copper connects them.", "Alt+2", "View"),
    c!("view.3d", "Open 3D view", "See the assembled board in 3D.", "Alt+3", "View"),
    c!("view.mfg", "Open manufacturing", "Check readiness and export files for the factory.", "Alt+4", "View"),
    c!("view.fit", "Zoom to fit", "Fit the whole design in the window.", "Home", "View"),
    c!("view.zoom_in", "Zoom in", "", "Equal", "View"),
    c!("view.zoom_out", "Zoom out", "", "Minus", "View"),
    c!("view.theme", "Switch light / dark theme", "", "Ctrl+Shift+L", "View"),
    c!("view.mode", "Switch beginner / professional mode", "Professional mode shows advanced tools: stackup, net classes, length matching, batch editing and scripting.", "Ctrl+Shift+M", "View"),
    c!("view.palette", "Search commands", "Find any command, part or net by typing.", "Ctrl+K", "View"),
    c!("view.left", "Show / hide left panel", "", "Ctrl+B", "View"),
    c!("view.right", "Show / hide right panel", "", "Ctrl+J", "View"),
    c!("view.ratsnest", "Show / hide ratsnest", "The thin lines that show connections still to be routed.", "", "View"),
    c!("tool.select", "Select tool", "Click to select, drag to move, drag on empty space to select an area.", "S", "Tools"),
    c!("tool.wire", "Wire tool", "Click a pin, then click where the wire should go. Wires make electrical connections.", "W", "Tools"),
    c!("tool.label", "Net label tool", "Give a connection a name. Everything with the same name is connected, even across sheets.", "N", "Tools"),
    c!("tool.noconnect", "No-connect flag", "Mark a pin as intentionally unused so the checker does not warn about it.", "Q", "Tools"),
    c!("tool.text", "Text note", "Place a note on the schematic.", "Shift+T", "Tools"),
    c!("tool.place", "Place a part", "Search the library and place a component.", "P", "Tools"),
    c!("tool.power", "Place ground symbol", "Ground is the common return path for every circuit.", "G", "Tools"),
    c!("tool.track", "Track tool", "Draw copper between pads. Click a pad to start; V adds a via and switches layer.", "T", "Tools"),
    c!("tool.via", "Via tool", "A plated hole that connects copper on different layers.", "V", "Tools"),
    c!("tool.pour", "Copper pour tool", "Drag an area to fill with copper, usually connected to GND.", "Z", "Tools"),
    c!("tool.outline", "Board outline tool", "Drag to set the board shape the factory will cut.", "O", "Tools"),
    c!("tool.measure", "Measure tool", "Drag to measure a distance.", "M", "Tools"),
    c!("sch.annotate", "Renumber parts", "Give every part a unique name (R1, R2, C1…), ordered by position.", "Shift+A", "Schematic"),
    c!("sch.erc", "Check schematic (ERC)", "Look for unconnected pins, missing power and other electrical mistakes.", "Shift+E", "Schematic"),
    c!("sch.add_sheet", "Add sheet", "Add another schematic page to the project.", "", "Schematic"),
    c!("sch.add_child", "Add child sheet", "Add a sub-sheet under the current one to organise a hierarchical design.", "", "Schematic", pro),
    c!("pcb.update", "Update board from schematic", "Bring new parts and connections from the schematic onto the board.", "Ctrl+U", "Board"),
    c!("pcb.place", "Place parts on board", "Arrange parts that are outside the outline onto the board.", "", "Board"),
    c!("pcb.drc", "Check board (DRC)", "Check spacing, widths, holes and unrouted connections.", "Shift+D", "Board"),
    c!("pcb.layer", "Next copper layer", "Switch the active copper layer.", "L", "Board"),
    c!("pcb.highlight", "Highlight net", "Highlight every connection of the selected item's net.", "H", "Board"),
    c!("pcb.gnd_pour", "Fill board with ground", "Add a GND copper pour covering the board on the active layer.", "", "Board"),
    c!("pcb.stackup", "Layer stackup & impedance", "Configure copper layers, dielectric and controlled-impedance widths.", "", "Board", pro),
    c!("pcb.rules", "Design rules & net classes", "Clearance, widths, vias, net classes, length matching and differential pairs.", "", "Board", pro),
    c!("align.left", "Align left", "Line up the selected parts on their left side.", "", "Arrange", pro),
    c!("align.top", "Align top", "Line up the selected parts at the top.", "", "Arrange", pro),
    c!("align.hcenter", "Align centres vertically", "", "", "Arrange", pro),
    c!("align.distx", "Distribute horizontally", "Space the selected parts evenly left to right.", "", "Arrange", pro),
    c!("align.disty", "Distribute vertically", "", "", "Arrange", pro),
    c!("mfg.export", "Export manufacturing files", "Gerbers, drill, BOM, pick-and-place and assembly drawings.", "Ctrl+E", "Manufacturing"),
    c!("mfg.step", "Export 3D model (STEP)", "A mechanical model for enclosure design.", "", "Manufacturing"),
    c!("mfg.obj", "Export 3D model (OBJ)", "A mesh for rendering tools.", "", "Manufacturing"),
    c!("help.tutorial", "Start the first-board tutorial", "A guided, step-by-step walk through designing a board.", "F1", "Help"),
    c!("help.glossary", "Explain a term", "Plain-language explanations of electronics and PCB words.", "", "Help"),
    c!("help.shortcuts", "Keyboard shortcuts", "View and change every shortcut.", "Ctrl+Slash", "Help"),
    c!("app.settings", "Settings", "Theme, units, grid, autosave, live checks and shortcuts.", "Ctrl+Comma", "Help"),
    c!("app.console", "Script console", "Automate with short commands: select, set, place, run…", "Ctrl+Shift+K", "Help", pro),
    c!("part.create", "Create a custom part…", "Make your own component: pins, symbol and footprint are generated for you.", "", "Library"),
];

pub fn find(id: &str) -> Option<&'static Cmd> {
    COMMANDS.iter().find(|c| c.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: KeyCode,
}

const NAMES: &[(&str, KeyCode)] = &[
    ("A", KeyCode::A), ("B", KeyCode::B), ("C", KeyCode::C), ("D", KeyCode::D), ("E", KeyCode::E), ("F", KeyCode::F), ("G", KeyCode::G), ("H", KeyCode::H), ("I", KeyCode::I), ("J", KeyCode::J), ("K", KeyCode::K), ("L", KeyCode::L), ("M", KeyCode::M),
    ("N", KeyCode::N), ("O", KeyCode::O), ("P", KeyCode::P), ("Q", KeyCode::Q), ("R", KeyCode::R), ("S", KeyCode::S), ("T", KeyCode::T), ("U", KeyCode::U), ("V", KeyCode::V), ("W", KeyCode::W), ("X", KeyCode::X), ("Y", KeyCode::Y), ("Z", KeyCode::Z),
    ("0", KeyCode::Key0), ("1", KeyCode::Key1), ("2", KeyCode::Key2), ("3", KeyCode::Key3), ("4", KeyCode::Key4), ("5", KeyCode::Key5), ("6", KeyCode::Key6), ("7", KeyCode::Key7), ("8", KeyCode::Key8), ("9", KeyCode::Key9),
    ("F1", KeyCode::F1), ("F2", KeyCode::F2), ("F3", KeyCode::F3), ("F4", KeyCode::F4), ("F5", KeyCode::F5), ("F6", KeyCode::F6), ("F7", KeyCode::F7), ("F8", KeyCode::F8), ("F9", KeyCode::F9), ("F10", KeyCode::F10), ("F11", KeyCode::F11), ("F12", KeyCode::F12),
    ("Delete", KeyCode::Delete), ("Backspace", KeyCode::Backspace), ("Escape", KeyCode::Escape), ("Home", KeyCode::Home), ("End", KeyCode::End), ("Space", KeyCode::Space), ("Tab", KeyCode::Tab), ("Enter", KeyCode::Enter),
    ("Equal", KeyCode::Equal), ("Minus", KeyCode::Minus), ("Comma", KeyCode::Comma), ("Period", KeyCode::Period), ("Slash", KeyCode::Slash), ("PageUp", KeyCode::PageUp), ("PageDown", KeyCode::PageDown),
    ("Up", KeyCode::Up), ("Down", KeyCode::Down), ("Left", KeyCode::Left), ("Right", KeyCode::Right), ("Insert", KeyCode::Insert), ("Backquote", KeyCode::GraveAccent),
];

pub fn key_name(k: KeyCode) -> Option<&'static str> {
    NAMES.iter().find(|(_, c)| *c == k).map(|(n, _)| *n)
}

pub fn parse(s: &str) -> Option<Chord> {
    if s.is_empty() {
        return None;
    }
    let mut ch = Chord { ctrl: false, shift: false, alt: false, key: KeyCode::Unknown };
    for part in s.split('+') {
        match part {
            "Ctrl" => ch.ctrl = true,
            "Shift" => ch.shift = true,
            "Alt" => ch.alt = true,
            p => ch.key = NAMES.iter().find(|(n, _)| *n == p)?.1,
        }
    }
    if ch.key == KeyCode::Unknown {
        None
    } else {
        Some(ch)
    }
}

pub fn chord_string(ctrl: bool, shift: bool, alt: bool, k: KeyCode) -> Option<String> {
    let n = key_name(k)?;
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+");
    }
    if shift {
        s.push_str("Shift+");
    }
    if alt {
        s.push_str("Alt+");
    }
    s.push_str(n);
    Some(s)
}

pub fn pretty(s: &str) -> String {
    s.replace("Equal", "=").replace("Minus", "−").replace("Comma", ",").replace("Slash", "/").replace("Backquote", "`")
}

/// Glossary used by contextual help ("?" buttons, the Explain command and tutorials).
pub static GLOSSARY: &[(&str, &str)] = &[
    ("Schematic", "A drawing of the circuit that shows which pins connect, without caring where parts physically sit."),
    ("Net", "A group of pins that are all electrically connected. Wires and labels create nets; the board must connect every net with copper."),
    ("Net label", "A name attached to a wire. Every place with the same name is connected, even on other sheets, without drawing a long wire."),
    ("Footprint", "The pattern of copper pads a part is soldered to. Each schematic symbol needs one to appear on the board."),
    ("Designator", "A part's unique name on the board, like R1 or U3. The letter tells the kind of part: R resistor, C capacitor, U chip, D diode."),
    ("ERC", "Electrical Rule Check: finds schematic mistakes such as floating inputs, missing power or two outputs fighting each other."),
    ("DRC", "Design Rule Check: verifies the board can be manufactured — copper gaps, track widths, hole sizes, and that everything is connected."),
    ("Ratsnest", "Thin straight lines on the board showing connections from the schematic that are not yet drawn in copper."),
    ("Track", "A copper path on the board that carries current between pads. Wider tracks carry more current."),
    ("Via", "A small plated hole that connects a track on one copper layer to another layer."),
    ("Clearance", "The minimum gap between copper of different nets. Too small and the factory may short them together."),
    ("Annular ring", "The ring of copper left around a drilled hole. If too thin, a slightly off-centre drill can break the connection."),
    ("Copper pour", "A large filled copper area, usually ground. It lowers noise and saves drawing many ground tracks."),
    ("Solder mask", "The coloured coating (often green) that covers copper and leaves openings only where parts are soldered."),
    ("Silkscreen", "The printed white text and outlines on the board that help with assembly."),
    ("Gerber", "The standard file format factories use to make each board layer."),
    ("BOM", "Bill of Materials: the shopping list of every part, quantity and order number."),
    ("Pick and place", "A file listing each part's position and rotation, used by assembly robots."),
    ("Stackup", "The order and thickness of copper and insulating layers in the board. It sets impedance and how many routing layers you have."),
    ("Impedance", "How a track resists fast-changing signals. High-speed lines (USB, Ethernet) need a specific value, set by track width and the stackup."),
    ("Differential pair", "Two tracks carrying opposite copies of a signal, routed side by side with equal length (USB D+/D−)."),
    ("Length matching", "Making several tracks the same length so their signals arrive at the same time."),
    ("Decoupling capacitor", "A small capacitor (often 100 nF) placed right next to a chip's power pin to smooth sudden current demands."),
    ("Hierarchical sheet", "A sub-page of the schematic. Large designs are split into blocks (power, MCU, sensors) that are easier to read."),
];
