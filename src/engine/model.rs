//! The design data model. One `Document` holds the schematic sheets, the board and the
//! component list shared by both editors, so a part is the same object in both views.

use super::geom::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Id = u64;

// ---------------------------------------------------------------- library definitions

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinType {
    Passive,
    Input,
    Output,
    Bidir,
    PowerIn,
    PowerOut,
    NoConnect,
}

impl PinType {
    pub fn label(self) -> &'static str {
        match self {
            PinType::Passive => "Passive",
            PinType::Input => "Input",
            PinType::Output => "Output",
            PinType::Bidir => "Bidirectional",
            PinType::PowerIn => "Power input",
            PinType::PowerOut => "Power output",
            PinType::NoConnect => "Not connected",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymShape {
    Resistor,
    Capacitor,
    PolarCap,
    Inductor,
    Diode,
    Led,
    Npn,
    Nmos,
    Opamp,
    Box,
    Button,
    Crystal,
    Battery,
    Ground,
    Supply,
    Fuse,
    /// Drawn from `SymbolDef::gfx` (symbols imported from other tools).
    Custom,
}

/// One drawing primitive of a custom symbol, in symbol-local schematic units (y down).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SymGfx {
    /// Open or closed polyline; `fill`: 0 none, 1 body colour, 2 line colour.
    Poly { pts: Vec<Pt>, closed: bool, fill: u8 },
    Circle { c: Pt, r: f32, fill: u8 },
    Text { p: Pt, text: String, size: f32 },
}

pub const PIN_TEXT_HIDE_NAMES: u8 = 1;
pub const PIN_TEXT_HIDE_NUMS: u8 = 2;
/// Pin names drawn beside the pin line instead of inside the body.
pub const PIN_TEXT_NAMES_OUTSIDE: u8 = 4;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SymPin {
    pub num: String,
    pub name: String,
    /// Connection point, relative to the symbol origin (schematic units, 1 = 10 mil).
    pub pos: Pt,
    /// Direction the pin leaves the body: 0 right, 1 up, 2 left, 3 down.
    pub dir: u8,
    pub len: f32,
    pub etype: PinType,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SymbolDef {
    pub shape: SymShape,
    /// Body half-size for box shaped symbols.
    pub half: Pt,
    pub pins: Vec<SymPin>,
    /// Drawing for `SymShape::Custom`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gfx: Vec<SymGfx>,
    /// PIN_TEXT_* flags.
    #[serde(default)]
    pub pin_text: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadShape {
    Round,
    Rect,
    Oval,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PadDef {
    pub num: String,
    pub pos: Pt,
    pub size: Pt,
    pub shape: PadShape,
    /// Drill diameter in mm, 0 for surface mount pads.
    pub drill: f32,
    /// Extra rotation in degrees (counter-clockwise on screen), for pads that are not
    /// square to the footprint (45° parts). 0 for almost every pad.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f32,
    /// Surface pad on the far side of the board from its footprint (edge connectors,
    /// edge-mounted plugs with pads on both faces).
    #[serde(default, skip_serializing_if = "is_false")]
    pub back: bool,
    /// Corner rounding of a rectangular pad: radius as a fraction of its shorter side
    /// (0 = sharp corners, 0.25 = KiCad's usual rounded rectangle, 0.5 = fully round ends).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub corner: f32,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}
fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FootprintDef {
    pub name: String,
    pub pads: Vec<PadDef>,
    /// Courtyard half size (mm), centred on the origin.
    pub court: Pt,
    pub silk: Vec<(Pt, Pt)>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind {
    Block,
    Cylinder,
    Chip,
    Led,
    Header,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Model3d {
    pub kind: BodyKind,
    /// Width, length, height in mm.
    pub size: [f32; 3],
    pub color: [u8; 3],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mount {
    Smd,
    Tht,
    Virtual,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PartDef {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub prefix: String,
    pub value: String,
    pub package: String,
    pub mount: Mount,
    pub manufacturer: String,
    pub mpn: String,
    pub supplier: String,
    pub supplier_pn: String,
    pub datasheet: String,
    pub price: f32,
    pub stock: u32,
    pub specs: Vec<(String, String)>,
    pub symbol: SymbolDef,
    pub footprint: Option<FootprintDef>,
    pub model: Option<Model3d>,
    /// Power symbols: the value names the global net they join.
    pub power_port: bool,
    pub custom: bool,
}

// ---------------------------------------------------------------- design objects

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PcbPlace {
    pub pos: Pt,
    pub rot: u8,
    pub bottom: bool,
    pub locked: bool,
    /// Where the designator is printed on the silkscreen (None = centred on the part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<SilkLabel>,
}

/// A designator printed on the silkscreen, in the footprint's own frame.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SilkLabel {
    pub pos: Pt,
    /// Text angle relative to the footprint, degrees counter-clockwise on screen.
    pub angle: f32,
    /// Character height in mm.
    pub size: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component {
    pub id: Id,
    pub part: String,
    pub designator: String,
    pub value: String,
    pub sheet: Id,
    pub pos: Pt,
    pub rot: u8,
    pub mirror: bool,
    pub pcb: Option<PcbPlace>,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    /// Footprint override; empty = the part's default footprint.
    #[serde(default)]
    pub footprint: String,
    /// Multi-unit parts (e.g. one op-amp of a dual package): this symbol's unit, 1 = A.
    /// 0 for ordinary single-symbol parts.
    #[serde(default)]
    pub unit: u8,
    /// Extra units point at the component that owns the footprint and the BOM line;
    /// their pins belong to that component electrically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_of: Option<Id>,
    /// Where the designator / value text sits, relative to `pos` (None = automatic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_at: Option<Pt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub val_at: Option<Pt>,
    /// Bit 0 hides the designator, bit 1 the value; bit 2 draws the designator and
    /// bit 3 the value vertically (TEXT_REF_VERT / TEXT_VAL_VERT).
    #[serde(default)]
    pub hide_texts: u8,
    /// Height of the designator and value text in schematic units (0 = the app's default).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub text_size: f32,
}

pub const TEXT_REF_VERT: u8 = 4;
pub const TEXT_VAL_VERT: u8 = 8;

impl Component {
    pub fn new(id: Id, part: &str, designator: String, value: String, sheet: Id, pos: Pt) -> Component {
        Component { id, part: part.into(), designator, value, sheet, pos, rot: 0, mirror: false, pcb: None, fields: Default::default(), footprint: String::new(), unit: 0, unit_of: None, ref_at: None, val_at: None, hide_texts: 0, text_size: 0.0 }
    }
    /// The component that owns this one's pins (itself unless it is an extra unit).
    pub fn owner(&self) -> Id {
        self.unit_of.unwrap_or(self.id)
    }
    /// Designator as shown on the schematic, with the unit letter for multi-unit parts.
    pub fn shown_designator(&self) -> String {
        if self.unit > 0 && self.unit <= 26 {
            format!("{}{}", self.designator, (b'A' + self.unit - 1) as char)
        } else {
            self.designator.clone()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub id: Id,
    pub a: Pt,
    pub b: Pt,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NetLabel {
    pub id: Id,
    pub pos: Pt,
    pub name: String,
    /// How it is drawn: LABEL_FLAG (a tag that points at the wire, side picked from the
    /// wiring), LABEL_TEXT (plain text sitting on the wire, as KiCad's local labels),
    /// LABEL_GLOBAL or LABEL_SHEET (a tag facing `angle`).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub style: u8,
    /// Direction the text runs from `pos`: 0 right, 90 up, 180 left, 270 down.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub angle: u16,
    /// Text shown instead of `name` (e.g. without the sheet path that keeps names unique).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shown: String,
}

pub const LABEL_FLAG: u8 = 0;
pub const LABEL_TEXT: u8 = 1;
pub const LABEL_GLOBAL: u8 = 2;
pub const LABEL_SHEET: u8 = 3;

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}
fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

impl NetLabel {
    pub fn new(id: Id, pos: Pt, name: String) -> NetLabel {
        NetLabel { id, pos, name, ..Default::default() }
    }
    pub fn text(&self) -> &str {
        if self.shown.is_empty() {
            &self.name
        } else {
            &self.shown
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoConnect {
    pub id: Id,
    pub pos: Pt,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetText {
    pub id: Id,
    pub pos: Pt,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub name: String,
    /// Child sheet ids, for the hierarchy tree.
    #[serde(default)]
    pub parent: Option<Id>,
    pub wires: Vec<Wire>,
    pub labels: Vec<NetLabel>,
    pub noconnects: Vec<NoConnect>,
    #[serde(default)]
    pub texts: Vec<SheetText>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Layer {
    TopCu,
    In1,
    In2,
    In3,
    In4,
    BotCu,
    TopSilk,
    BotSilk,
    TopMask,
    BotMask,
    TopPaste,
    BotPaste,
    Outline,
    Doc,
}

pub const COPPER_ORDER: [Layer; 6] = [Layer::TopCu, Layer::In1, Layer::In2, Layer::In3, Layer::In4, Layer::BotCu];
pub const ALL_LAYERS: [Layer; 14] = [
    Layer::TopCu,
    Layer::In1,
    Layer::In2,
    Layer::In3,
    Layer::In4,
    Layer::BotCu,
    Layer::TopSilk,
    Layer::BotSilk,
    Layer::TopMask,
    Layer::BotMask,
    Layer::TopPaste,
    Layer::BotPaste,
    Layer::Outline,
    Layer::Doc,
];

impl Layer {
    pub fn name(self) -> &'static str {
        match self {
            Layer::TopCu => "Top copper",
            Layer::In1 => "Inner 1",
            Layer::In2 => "Inner 2",
            Layer::In3 => "Inner 3",
            Layer::In4 => "Inner 4",
            Layer::BotCu => "Bottom copper",
            Layer::TopSilk => "Top silkscreen",
            Layer::BotSilk => "Bottom silkscreen",
            Layer::TopMask => "Top solder mask",
            Layer::BotMask => "Bottom solder mask",
            Layer::TopPaste => "Top paste",
            Layer::BotPaste => "Bottom paste",
            Layer::Outline => "Board outline",
            Layer::Doc => "Documentation",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Layer::TopCu => "TOP",
            Layer::In1 => "IN1",
            Layer::In2 => "IN2",
            Layer::In3 => "IN3",
            Layer::In4 => "IN4",
            Layer::BotCu => "BOT",
            Layer::TopSilk => "TSK",
            Layer::BotSilk => "BSK",
            Layer::TopMask => "TSM",
            Layer::BotMask => "BSM",
            Layer::TopPaste => "TPS",
            Layer::BotPaste => "BPS",
            Layer::Outline => "OUT",
            Layer::Doc => "DOC",
        }
    }
    pub fn is_copper(self) -> bool {
        matches!(self, Layer::TopCu | Layer::In1 | Layer::In2 | Layer::In3 | Layer::In4 | Layer::BotCu)
    }
    pub fn explain(self) -> &'static str {
        match self {
            Layer::TopCu | Layer::BotCu => "Copper on the outside of the board. Traces and pads here carry current between parts.",
            Layer::In1 | Layer::In2 | Layer::In3 | Layer::In4 => "Copper buried inside a multilayer board, often used as a solid ground or power plane.",
            Layer::TopSilk | Layer::BotSilk => "White printed ink: part outlines and names that help people assemble the board.",
            Layer::TopMask | Layer::BotMask => "The coloured coating that protects copper. Openings in it expose pads for soldering.",
            Layer::TopPaste | Layer::BotPaste => "Stencil openings where solder paste is applied for surface-mount parts.",
            Layer::Outline => "The shape the factory cuts the board to.",
            Layer::Doc => "Notes for people; never manufactured.",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: Id,
    pub a: Pt,
    pub b: Pt,
    pub width: f32,
    pub layer: Layer,
    pub net: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Via {
    pub id: Id,
    pub pos: Pt,
    pub dia: f32,
    pub drill: f32,
    pub net: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pour {
    pub id: Id,
    pub poly: Vec<Pt>,
    pub layer: Layer,
    pub net: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dimension {
    pub id: Id,
    pub a: Pt,
    pub b: Pt,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StackLayer {
    pub name: String,
    pub copper_oz: f32,
    /// Dielectric below this copper layer.
    pub dielectric_mm: f32,
    pub er: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    pub outline: Vec<Pt>,
    pub copper_layers: u8,
    pub thickness: f32,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub pours: Vec<Pour>,
    #[serde(default)]
    pub dims: Vec<Dimension>,
    pub stack: Vec<StackLayer>,
    pub mask_color: [u8; 3],
    pub silk_color: [u8; 3],
}

impl Board {
    pub fn copper(&self) -> Vec<Layer> {
        match self.copper_layers {
            0..=2 => vec![Layer::TopCu, Layer::BotCu],
            3..=4 => vec![Layer::TopCu, Layer::In1, Layer::In2, Layer::BotCu],
            _ => vec![Layer::TopCu, Layer::In1, Layer::In2, Layer::In3, Layer::In4, Layer::BotCu],
        }
    }
    pub fn outline_box(&self) -> Bx {
        let mut b = Bx::empty();
        for p in &self.outline {
            b.add_pt(*p);
        }
        b
    }
    pub fn default_stack(n: u8) -> Vec<StackLayer> {
        let layers = match n {
            0..=2 => 2,
            3..=4 => 4,
            _ => 6,
        };
        let total = 1.6;
        let gap = total / (layers as f32 - 1.0);
        (0..layers)
            .map(|i| StackLayer {
                name: if i == 0 { "Top".into() } else if i == layers - 1 { "Bottom".into() } else { format!("Inner {}", i) },
                copper_oz: if i == 0 || i == layers - 1 { 1.0 } else { 0.5 },
                dielectric_mm: if i == layers - 1 { 0.0 } else if layers == 2 { 1.5 } else if i == 0 || i == layers - 2 { 0.2 } else { gap },
                er: 4.5,
            })
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetClass {
    pub name: String,
    /// Nets in this class: exact names or prefixes ending in '*'.
    pub patterns: Vec<String>,
    pub track_width: f32,
    pub clearance: f32,
    #[serde(default)]
    pub target_length: f32,
    #[serde(default)]
    pub length_tolerance: f32,
}

impl NetClass {
    pub fn matches(&self, net: &str) -> bool {
        self.patterns.iter().any(|p| {
            if let Some(pre) = p.strip_suffix('*') {
                net.starts_with(pre)
            } else {
                p == net
            }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignRules {
    pub clearance: f32,
    pub track_width: f32,
    pub min_track: f32,
    pub via_dia: f32,
    pub via_drill: f32,
    pub min_drill: f32,
    pub min_annular: f32,
    pub edge_clearance: f32,
    pub hole_to_hole: f32,
    pub mask_expansion: f32,
    pub classes: Vec<NetClass>,
    #[serde(default)]
    pub diff_pairs: Vec<(String, String)>,
}

impl Default for DesignRules {
    fn default() -> Self {
        DesignRules {
            clearance: 0.2,
            track_width: 0.25,
            min_track: 0.15,
            via_dia: 0.6,
            via_drill: 0.3,
            min_drill: 0.3,
            min_annular: 0.13,
            edge_clearance: 0.3,
            hole_to_hole: 0.25,
            mask_expansion: 0.05,
            classes: vec![NetClass {
                name: "Power".into(),
                patterns: vec!["GND".into(), "VCC".into(), "+*".into(), "VBUS".into(), "VIN".into()],
                track_width: 0.5,
                clearance: 0.25,
                target_length: 0.0,
                length_tolerance: 0.0,
            }],
            diff_pairs: vec![],
        }
    }
}

impl DesignRules {
    pub fn class_for(&self, net: &str) -> Option<&NetClass> {
        self.classes.iter().find(|c| c.matches(net))
    }
    pub fn width_for(&self, net: &str) -> f32 {
        self.class_for(net).map(|c| c.track_width).unwrap_or(self.track_width)
    }
    pub fn clearance_for(&self, a: &str, b: &str) -> f32 {
        let ca = self.class_for(a).map(|c| c.clearance).unwrap_or(self.clearance);
        let cb = self.class_for(b).map(|c| c.clearance).unwrap_or(self.clearance);
        ca.max(cb)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FabProfile {
    pub name: String,
    pub min_track: f32,
    pub min_space: f32,
    pub min_drill: f32,
    pub min_annular: f32,
    pub max_layers: u8,
    pub max_w: f32,
    pub max_h: f32,
}

pub fn fab_profiles() -> Vec<FabProfile> {
    vec![
        FabProfile { name: "Standard prototype (6/6 mil)".into(), min_track: 0.152, min_space: 0.152, min_drill: 0.3, min_annular: 0.13, max_layers: 6, max_w: 500.0, max_h: 400.0 },
        FabProfile { name: "Advanced (4/4 mil)".into(), min_track: 0.1, min_space: 0.1, min_drill: 0.2, min_annular: 0.1, max_layers: 6, max_w: 500.0, max_h: 400.0 },
        FabProfile { name: "Hobby / home etching (10/10 mil)".into(), min_track: 0.254, min_space: 0.254, min_drill: 0.6, min_annular: 0.3, max_layers: 2, max_w: 160.0, max_h: 100.0 },
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub time: u64,
    pub label: String,
    pub doc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub name: String,
    pub created: u64,
    pub sheets: Vec<Sheet>,
    pub components: Vec<Component>,
    pub board: Board,
    pub rules: DesignRules,
    #[serde(default)]
    pub custom_parts: Vec<PartDef>,
    pub next_id: Id,
    #[serde(default)]
    pub fab_profile: usize,
    #[serde(default)]
    pub versions: Vec<Version>,
    /// Page size per sheet in schematic units, for sheets that are not the default size
    /// (imported drawings keep their A4/A3/... page).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pages: BTreeMap<Id, Pt>,
}

/// Default schematic page (schematic units).
pub const DEFAULT_PAGE: Pt = pt(1000.0, 700.0);

impl Document {
    pub fn new(name: &str, w: f32, h: f32, layers: u8) -> Document {
        let mut d = Document {
            name: name.to_string(),
            created: now_secs(),
            sheets: vec![],
            components: vec![],
            board: Board {
                outline: vec![pt(0.0, 0.0), pt(w, 0.0), pt(w, h), pt(0.0, h)],
                copper_layers: layers,
                thickness: 1.6,
                tracks: vec![],
                vias: vec![],
                pours: vec![],
                dims: vec![],
                stack: Board::default_stack(layers),
                mask_color: [22, 110, 64],
                silk_color: [240, 240, 236],
            },
            rules: DesignRules::default(),
            custom_parts: vec![],
            next_id: 1,
            fab_profile: 0,
            versions: vec![],
            pages: BTreeMap::new(),
        };
        let id = d.new_id();
        d.sheets.push(Sheet { id, name: "Main".into(), parent: None, wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] });
        d
    }

    pub fn new_id(&mut self) -> Id {
        let i = self.next_id;
        self.next_id += 1;
        i
    }

    pub fn sheet(&self, id: Id) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.id == id)
    }
    pub fn sheet_mut(&mut self, id: Id) -> Option<&mut Sheet> {
        self.sheets.iter_mut().find(|s| s.id == id)
    }
    pub fn comp(&self, id: Id) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }
    pub fn comp_mut(&mut self, id: Id) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }
    pub fn page(&self, sheet: Id) -> Pt {
        self.pages.get(&sheet).copied().unwrap_or(DEFAULT_PAGE)
    }
    pub fn comp_by_ref(&self, des: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.designator.eq_ignore_ascii_case(des))
    }

    /// Without the version snapshots (used for undo and for snapshots themselves).
    pub fn to_json_lean(&self) -> String {
        let mut c = self.clone();
        c.versions.clear();
        serde_json::to_string(&c).unwrap_or_default()
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What the user has selected; shared by both editors so selection cross-probes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sel {
    Comp(Id),
    Wire(Id),
    Label(Id),
    NoConn(Id),
    Text(Id),
    Track(Id),
    Via(Id),
    Pour(Id),
    Dim(Id),
}
