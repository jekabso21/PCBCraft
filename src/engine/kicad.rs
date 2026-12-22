//! KiCad project import (KiCad 6 – 10 file formats).
//!
//! Reads a `.kicad_pro` project with its root `.kicad_sch` (and every sub-sheet it uses)
//! and its `.kicad_pcb`, and turns them into one CADCraft [`Document`]:
//!
//! * schematic symbols become custom parts drawn from KiCad's own symbol graphics, with
//!   their pins, names, numbers, units (U1A, U1B …) and orientation;
//! * wires, junctions, net labels, global labels, power symbols, no-connect flags and
//!   notes are copied; hierarchical sheets become child sheets (a sheet used twice
//!   becomes two sheets, with each instance's own designators);
//! * footprints become each part's footprint (pads, holes, silkscreen, courtyard), placed
//!   where they are on the board, on the same side and rotation;
//! * tracks (arcs are split into short segments), vias, copper zones, the board outline,
//!   the layer stackup and the project's design rules and net classes are copied.
//!
//! Nets are recomputed from the imported schematic, then every track, via and zone is
//! renamed to the matching CADCraft net (worked out from the pads it is connected to in
//! KiCad), so the board stays connected exactly as it was.
//!
//! Everything that could not be carried over is listed in [`ImportReport::notes`].

use super::geom::*;
use super::library::Library;
use super::model::*;
use super::netlist;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- S-expressions

#[derive(Debug, Clone)]
pub enum Sx {
    Atom(String),
    List(Vec<Sx>),
}

pub fn parse_sx(src: &str) -> Result<Sx, String> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut stack: Vec<Vec<Sx>> = vec![];
    while i < b.len() {
        match b[i] {
            b'(' => {
                stack.push(vec![]);
                i += 1;
            }
            b')' => {
                let l = stack.pop().ok_or("the file has an unmatched ')'")?;
                let node = Sx::List(l);
                match stack.last_mut() {
                    Some(top) => top.push(node),
                    None => return Ok(node),
                }
                i += 1;
            }
            b'"' => {
                i += 1;
                let mut s = Vec::new();
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        i += 1;
                        s.push(match b[i] {
                            b'n' => b'\n',
                            b't' => b'\t',
                            x => x,
                        });
                    } else {
                        s.push(b[i]);
                    }
                    i += 1;
                }
                i += 1;
                stack.last_mut().ok_or("text outside of any list")?.push(Sx::Atom(String::from_utf8_lossy(&s).into_owned()));
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                let st = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'(' && b[i] != b')' {
                    i += 1;
                }
                stack.last_mut().ok_or("text outside of any list")?.push(Sx::Atom(String::from_utf8_lossy(&b[st..i]).into_owned()));
            }
        }
    }
    Err("the file ends before its last ')' — it may be cut short".into())
}

impl Sx {
    pub fn list(&self) -> &[Sx] {
        match self {
            Sx::List(v) => v,
            _ => &[],
        }
    }
    pub fn head(&self) -> &str {
        match self.list().first() {
            Some(Sx::Atom(a)) => a,
            _ => "",
        }
    }
    pub fn at(&self, i: usize) -> Option<&str> {
        match self.list().get(i) {
            Some(Sx::Atom(a)) => Some(a),
            _ => None,
        }
    }
    pub fn num(&self, i: usize) -> f64 {
        self.at(i).and_then(|s| s.parse().ok()).unwrap_or(0.0)
    }
    pub fn get(&self, name: &str) -> Option<&Sx> {
        self.list().iter().find(|c| c.head() == name)
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Sx> + 'a {
        self.list().iter().filter(move |c| c.head() == name)
    }
    /// `(name "value")` → value.
    pub fn s(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(|c| c.at(1))
    }
    /// A bare atom `name`, or `(name yes)` / `(name)`.
    pub fn flag(&self, name: &str) -> bool {
        self.list().iter().any(|c| match c {
            Sx::Atom(a) => a == name,
            Sx::List(_) => c.head() == name && c.at(1).map(|v| v != "no").unwrap_or(true),
        })
    }
    pub fn yes(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(|c| c.at(1)).map(|v| v == "yes")
    }
    pub fn prop(&self, key: &str) -> Option<&str> {
        self.all("property").find(|p| p.at(1) == Some(key)).and_then(|p| p.at(2))
    }
    pub fn prop_node(&self, key: &str) -> Option<&Sx> {
        self.all("property").find(|p| p.at(1) == Some(key))
    }
    /// `(at x y [angle])`-style child as (x, y, angle).
    pub fn xya(&self, name: &str) -> Option<(f64, f64, f64)> {
        self.get(name).map(|c| (c.num(1), c.num(2), c.num(3)))
    }
    /// Text hidden either by `(hide yes)` or by a `hide` inside `(effects …)`.
    pub fn hidden(&self) -> bool {
        self.flag("hide") || self.get("effects").map(|e| e.flag("hide")).unwrap_or(false)
    }
}

// ---------------------------------------------------------------- report

#[derive(Default, Debug, Clone)]
pub struct ImportReport {
    pub project: String,
    pub sheets: usize,
    pub symbols: usize,
    pub footprints: usize,
    pub tracks: usize,
    pub vias: usize,
    pub zones: usize,
    pub nets: usize,
    /// Things that were approximated or left out, in plain words.
    pub notes: Vec<String>,
}

impl ImportReport {
    pub fn summary(&self) -> String {
        format!(
            "{} sheet(s), {} symbol(s), {} footprint(s), {} track segment(s), {} via(s), {} copper zone(s), {} net(s)",
            self.sheets, self.symbols, self.footprints, self.tracks, self.vias, self.zones, self.nets
        )
    }
}

#[derive(Default)]
struct Counts(BTreeMap<&'static str, usize>);
impl Counts {
    fn add(&mut self, k: &'static str) {
        *self.0.entry(k).or_default() += 1;
    }
}

// ---------------------------------------------------------------- units and geometry

/// Schematic: KiCad millimetres → CADCraft schematic units (1 unit = 10 mil = 0.254 mm).
fn su(v: f64) -> f32 {
    ((v / 0.254) * 1000.0).round() as f32 / 1000.0
}
fn spt(x: f64, y: f64) -> Pt {
    pt(su(x), su(y))
}
/// Board: millimetres, rounded to 1 µm.
fn mm(v: f64) -> f32 {
    ((v * 1000.0).round() / 1000.0) as f32
}

/// Rotate (x, y) by `deg` degrees counter-clockwise as seen on screen (y down) — KiCad's convention.
fn rot_deg(x: f64, y: f64, deg: f64) -> (f64, f64) {
    if deg == 0.0 {
        return (x, y);
    }
    let (s, c) = deg.to_radians().sin_cos();
    (x * c + y * s, -x * s + y * c)
}

/// Points along the arc from `s` through `m` to `e` (every 1–5°, finer for big arcs).
fn arc_pts(s: (f64, f64), m: (f64, f64), e: (f64, f64)) -> Vec<(f64, f64)> {
    let (ax, ay) = s;
    let (bx, by) = m;
    let (cx, cy) = e;
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return vec![s, e];
    }
    let ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
    let r = ((ax - ux).powi(2) + (ay - uy).powi(2)).sqrt();
    let tau = std::f64::consts::TAU;
    let norm = |a: f64| ((a % tau) + tau) % tau;
    let a0 = (ay - uy).atan2(ax - ux);
    let am = (by - uy).atan2(bx - ux);
    let a1 = (cy - uy).atan2(cx - ux);
    let span_ccw = norm(a1 - a0);
    let span = if norm(am - a0) <= span_ccw { span_ccw } else { span_ccw - tau };
    // Steps small enough that the straight pieces stay within 0.5 µm of the true curve
    // (so spacing checks match KiCad's), but never finer than 1° or coarser than 5°.
    let tol = 0.0005;
    let step = if r > tol { (2.0 * (1.0 - tol / r).acos()).clamp(1f64.to_radians(), 5f64.to_radians()) } else { 5f64.to_radians() };
    let n = ((span.abs() / step).ceil() as usize).max(2);
    let mut v: Vec<(f64, f64)> = (0..=n).map(|i| {
        let a = a0 + span * i as f64 / n as f64;
        (ux + r * a.cos(), uy + r * a.sin())
    }).collect();
    // Keep the exact end points so connections still meet.
    v[0] = s;
    let last = v.len() - 1;
    v[last] = e;
    v
}

fn circle_pts(c: (f64, f64), r: f64, n: usize) -> Vec<(f64, f64)> {
    (0..n).map(|i| {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        (c.0 + r * a.cos(), c.1 + r * a.sin())
    }).collect()
}

/// Points of a `(pts (xy …) (arc …))` list.
fn pts_of(n: &Sx) -> Vec<(f64, f64)> {
    let mut v = vec![];
    if let Some(p) = n.get("pts") {
        for it in p.list() {
            match it.head() {
                "xy" => v.push((it.num(1), it.num(2))),
                "arc" => {
                    let g = |k: &str| it.xya(k).map(|(x, y, _)| (x, y)).unwrap_or_default();
                    let a = arc_pts(g("start"), g("mid"), g("end"));
                    if v.last().map(|l: &(f64, f64)| (l.0 - a[0].0).abs() < 1e-9 && (l.1 - a[0].1).abs() < 1e-9).unwrap_or(false) {
                        v.extend_from_slice(&a[1..]);
                    } else {
                        v.extend(a);
                    }
                }
                _ => {}
            }
        }
    }
    v
}

/// Outline segments of one graphic item (`gr_line`, `fp_rect`, `arc`, …) in its own coordinates.
fn shape_segments(n: &Sx) -> Vec<Vec<(f64, f64)>> {
    let g = |k: &str| n.xya(k).map(|(x, y, _)| (x, y));
    let kind = n.head().trim_start_matches("gr_").trim_start_matches("fp_");
    match kind {
        "line" => match (g("start"), g("end")) {
            (Some(a), Some(b)) => vec![vec![a, b]],
            _ => vec![],
        },
        "rect" => match (g("start"), g("end")) {
            (Some(a), Some(b)) => vec![vec![a, (b.0, a.1), b, (a.0, b.1), a]],
            _ => vec![],
        },
        "arc" => match (g("start"), g("mid"), g("end")) {
            (Some(a), Some(m), Some(b)) => vec![arc_pts(a, m, b)],
            _ => vec![],
        },
        "circle" => match (g("center"), g("end")) {
            (Some(c), Some(e)) => {
                let r = ((e.0 - c.0).powi(2) + (e.1 - c.1).powi(2)).sqrt();
                let mut p = circle_pts(c, r, 48);
                p.push(p[0]);
                vec![p]
            }
            _ => vec![],
        },
        "poly" => {
            let mut p = pts_of(n);
            if p.len() > 2 {
                p.push(p[0]);
            }
            vec![p]
        }
        _ => vec![],
    }
}

fn layer_of(n: &Sx) -> &str {
    n.s("layer").unwrap_or("")
}

// ---------------------------------------------------------------- symbols

#[derive(Clone, Debug)]
struct KPin {
    num: String,
    name: String,
    pos: Pt,
    dir: u8,
    len: f32,
    etype: PinType,
    hidden: bool,
}

#[derive(Clone, Debug, Default)]
struct KUnit {
    pins: Vec<KPin>,
    gfx: Vec<SymGfx>,
}

#[derive(Clone, Debug, Default)]
struct KLibSym {
    power: bool,
    units: BTreeMap<u32, KUnit>,
    pin_text: u8,
    description: String,
    extends: Option<String>,
}

impl KLibSym {
    fn unit_count(&self) -> u32 {
        self.units.keys().copied().filter(|u| *u > 0).max().unwrap_or(1)
    }
}

fn pin_type(s: &str) -> PinType {
    match s {
        "input" => PinType::Input,
        "output" => PinType::Output,
        "bidirectional" | "tri_state" | "open_collector" | "open_emitter" => PinType::Bidir,
        "power_in" => PinType::PowerIn,
        "power_out" => PinType::PowerOut,
        "no_connect" => PinType::NoConnect,
        _ => PinType::Passive,
    }
}

/// KiCad text markup → plain text (`~` alone means "no name", `~{X}` is an overbar).
fn clean_name(s: &str) -> String {
    if s == "~" {
        return String::new();
    }
    let s = unescape(s);
    if s.contains("~{") || s.contains("_{") || s.contains("^{") {
        s.replace("~{", "").replace("_{", "").replace("^{", "").replace('}', "")
    } else {
        s
    }
}

/// KiCad writes some characters in names as `{slash}`, `{colon}` …
fn unescape(s: &str) -> String {
    if !s.contains('{') {
        return s.to_string();
    }
    s.replace("{slash}", "/")
        .replace("{backslash}", "\\")
        .replace("{lt}", "<")
        .replace("{gt}", ">")
        .replace("{colon}", ":")
        .replace("{dblquote}", "\"")
        .replace("{quote}", "'")
        .replace("{space}", " ")
        .replace("{tab}", " ")
        .replace("{return}", " ")
        .replace("{comma}", ",")
}

/// Members of a bus name: `D[0..7]` → D0 … D7, `USB{DP DM}` → USB.DP, USB.DM, `{A B}` → A, B.
fn bus_members(name: &str) -> Option<Vec<String>> {
    if let (Some(o), Some(c)) = (name.find('['), name.rfind(']')) {
        let pre = &name[..o];
        let range = &name[o + 1..c];
        let (a, b) = range.split_once("..")?;
        let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if (a - b).abs() > 4096 {
            return None;
        }
        let v: Vec<String> = if a <= b { (a..=b).map(|i| format!("{}{}", pre, i)).collect() } else { (b..=a).rev().map(|i| format!("{}{}", pre, i)).collect() };
        return Some(v);
    }
    if let (Some(o), Some(c)) = (name.find('{'), name.rfind('}')) {
        let pre = &name[..o];
        let inner = &name[o + 1..c];
        let mut v = vec![];
        for m in inner.split_whitespace() {
            // A member may itself be a vector bus.
            let ms = bus_members(m).unwrap_or_else(|| vec![m.to_string()]);
            for x in ms {
                v.push(if pre.is_empty() { x } else { format!("{}.{}", pre, x) });
            }
        }
        return Some(v);
    }
    None
}

fn fill_of(n: &Sx) -> u8 {
    match n.get("fill").and_then(|f| f.s("type")) {
        Some("background") | Some("color") => 1,
        Some("outline") => 2,
        _ => 0,
    }
}

/// Symbol library coordinates are y-up; CADCraft symbol coordinates are y-down.
fn lib_pt(x: f64, y: f64) -> Pt {
    spt(x, -y)
}

fn parse_unit_items(n: &Sx, unit: &mut KUnit) {
    for it in n.list() {
        let g = |k: &str| it.xya(k).map(|(x, y, _)| (x, y));
        match it.head() {
            "rectangle" => {
                if let (Some(a), Some(b)) = (g("start"), g("end")) {
                    unit.gfx.push(SymGfx::Poly { pts: vec![lib_pt(a.0, a.1), lib_pt(b.0, a.1), lib_pt(b.0, b.1), lib_pt(a.0, b.1)], closed: true, fill: fill_of(it) });
                }
            }
            "polyline" => {
                let p: Vec<Pt> = pts_of(it).into_iter().map(|(x, y)| lib_pt(x, y)).collect();
                if p.len() >= 2 {
                    let closed = p.len() > 2 && p[0].near(p[p.len() - 1], 0.01);
                    unit.gfx.push(SymGfx::Poly { pts: p, closed, fill: fill_of(it) });
                }
            }
            "circle" => {
                if let Some(c) = g("center") {
                    let r = it.get("radius").map(|r| r.num(1)).unwrap_or(0.0);
                    unit.gfx.push(SymGfx::Circle { c: lib_pt(c.0, c.1), r: su(r), fill: fill_of(it) });
                }
            }
            "arc" => {
                if let (Some(a), Some(m), Some(b)) = (g("start"), g("mid"), g("end")) {
                    let p: Vec<Pt> = arc_pts(a, m, b).into_iter().map(|(x, y)| lib_pt(x, y)).collect();
                    unit.gfx.push(SymGfx::Poly { pts: p, closed: false, fill: fill_of(it) });
                }
            }
            "bezier" => {
                let c = pts_of(it);
                if c.len() == 4 {
                    let p: Vec<Pt> = (0..=12)
                        .map(|i| {
                            let t = i as f64 / 12.0;
                            let u = 1.0 - t;
                            let x = u * u * u * c[0].0 + 3.0 * u * u * t * c[1].0 + 3.0 * u * t * t * c[2].0 + t * t * t * c[3].0;
                            let y = u * u * u * c[0].1 + 3.0 * u * u * t * c[1].1 + 3.0 * u * t * t * c[2].1 + t * t * t * c[3].1;
                            lib_pt(x, y)
                        })
                        .collect();
                    unit.gfx.push(SymGfx::Poly { pts: p, closed: false, fill: fill_of(it) });
                }
            }
            "text" => {
                if let (Some(t), Some((x, y, _))) = (it.at(1), it.xya("at")) {
                    if !it.hidden() {
                        let size = it.get("effects").and_then(|e| e.get("font")).and_then(|f| f.get("size")).map(|s| s.num(1)).unwrap_or(1.27);
                        unit.gfx.push(SymGfx::Text { p: lib_pt(x, y), text: clean_name(t), size: su(size) });
                    }
                }
            }
            "pin" => {
                let (x, y, a) = it.xya("at").unwrap_or_default();
                let len = it.get("length").map(|l| l.num(1)).unwrap_or(2.54);
                // KiCad's angle points from the connection point into the body; CADCraft stores
                // the direction the pin leaves the body (0 right, 1 up, 2 left, 3 down).
                let dir = match ((a / 90.0).round() as i64).rem_euclid(4) {
                    0 => 2,
                    1 => 3,
                    2 => 0,
                    _ => 1,
                };
                let hidden = it.flag("hide");
                unit.pins.push(KPin {
                    num: it.get("number").and_then(|n| n.at(1)).unwrap_or("").to_string(),
                    name: clean_name(it.get("name").and_then(|n| n.at(1)).unwrap_or("")),
                    pos: lib_pt(x, y),
                    dir,
                    len: if hidden { 0.0 } else { su(len) },
                    etype: pin_type(it.at(1).unwrap_or("passive")),
                    hidden,
                });
            }
            _ => {}
        }
    }
}

fn parse_lib_symbols(root: &Sx) -> HashMap<String, KLibSym> {
    let mut out: HashMap<String, KLibSym> = HashMap::new();
    let Some(ls) = root.get("lib_symbols") else { return out };
    for sym in ls.all("symbol") {
        let Some(name) = sym.at(1) else { continue };
        let mut k = KLibSym { power: sym.get("power").is_some() || sym.flag("power"), ..Default::default() };
        if let Some(pn) = sym.get("pin_names") {
            if pn.flag("hide") {
                k.pin_text |= PIN_TEXT_HIDE_NAMES;
            }
            if pn.get("offset").map(|o| o.num(1) == 0.0).unwrap_or(false) {
                k.pin_text |= PIN_TEXT_NAMES_OUTSIDE;
            }
        }
        if sym.get("pin_numbers").map(|p| p.flag("hide")).unwrap_or(false) {
            k.pin_text |= PIN_TEXT_HIDE_NUMS;
        }
        k.description = sym.prop("Description").or(sym.prop("ki_description")).unwrap_or("").to_string();
        k.extends = sym.s("extends").map(|s| s.to_string());
        // Items placed directly in the symbol count as common to every unit.
        let mut common = KUnit::default();
        parse_unit_items(sym, &mut common);
        if !common.pins.is_empty() || !common.gfx.is_empty() {
            k.units.insert(0, common);
        }
        for sub in sym.all("symbol") {
            let sname = sub.at(1).unwrap_or("");
            // "<name>_<unit>_<body style>"; body style 2 is the alternate (De Morgan) drawing.
            let mut parts = sname.rsplitn(3, '_');
            let style: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
            let unit: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            if style > 1 {
                continue;
            }
            parse_unit_items(sub, k.units.entry(unit).or_default());
        }
        out.insert(name.to_string(), k);
    }
    // Derived symbols take their drawing from the symbol they extend.
    let names: Vec<String> = out.keys().cloned().collect();
    for n in names {
        let base = out[&n].extends.clone();
        if let Some(b) = base {
            let lib = n.split(':').next().unwrap_or("");
            let key = if out.contains_key(&b) { b.clone() } else { format!("{}:{}", lib, b) };
            if let Some(bs) = out.get(&key).cloned() {
                let e = out.get_mut(&n).unwrap();
                if e.units.values().all(|u| u.pins.is_empty()) {
                    e.units = bs.units;
                    e.power |= bs.power;
                }
            }
        }
    }
    out
}

/// KiCad symbol orientation → CADCraft quarter turns + mirror. KiCad applies the
/// rotation first and the mirror second, both in page space.
fn sym_orient(angle: f64, mirror: Option<&str>) -> (u8, bool) {
    let k = ((angle / 90.0).round() as i64).rem_euclid(4) as u8;
    let kicad = |v: Pt| {
        let r = v.rot(k);
        match mirror {
            Some("x") => pt(r.x, -r.y),
            Some("y") => pt(-r.x, r.y),
            _ => r,
        }
    };
    for m in [false, true] {
        for r in 0..4u8 {
            let ours = |v: Pt| (if m { v.mirror_x() } else { v }).rot(r);
            if [pt(1.0, 0.0), pt(0.0, 1.0)].iter().all(|v| ours(*v).near(kicad(*v), 1e-4)) {
                return (r, m);
            }
        }
    }
    (k, false)
}

#[cfg(test)]
pub fn sym_orient_pub(angle: f64, mirror: Option<&str>) -> (u8, bool) {
    sym_orient(angle, mirror)
}

// ---------------------------------------------------------------- board structures

#[derive(Clone, Debug)]
struct KPad {
    num: String,
    world: Pt,
    size: Pt,
    shape: PadShape,
    drill: f32,
    net: String,
    /// Rotation left over after quarter turns (degrees, on the board).
    angle: f32,
    back: bool,
    corner: f32,
}

#[derive(Clone, Debug)]
struct KFp {
    lib_name: String,
    path: String,
    reference: String,
    value: String,
    pos: Pt,
    rot: u8,
    bottom: bool,
    locked: bool,
    pads: Vec<KPad>,
    silk: Vec<(Pt, Pt)>,
    court: Vec<Pt>,
    exclude_bom: bool,
    dnp: bool,
    odd_rotation: bool,
    props: Vec<(String, String)>,
    /// Designator on the silkscreen: board position, absolute angle (degrees), height (mm).
    label: Option<(Pt, f32, f32)>,
}

impl KFp {
    fn silk_label(&self) -> Option<SilkLabel> {
        let (w, a, size) = self.label?;
        let p = self.to_local(w);
        Some(SilkLabel { pos: pt((p.x * 1000.0).round() / 1000.0, (p.y * 1000.0).round() / 1000.0), angle: a - self.rot as f32 * 90.0, size })
    }

    fn to_local(&self, w: Pt) -> Pt {
        let m = (w - self.pos).rot((4 - self.rot) % 4);
        if self.bottom {
            m.mirror_x()
        } else {
            m
        }
    }

    /// The footprint in CADCraft's form, in the footprint's own (placed) frame.
    fn footprint_def(&self) -> FootprintDef {
        let mut pads: Vec<PadDef> = self
            .pads
            .iter()
            .map(|p| PadDef {
                num: p.num.clone(),
                pos: self.to_local(p.world),
                size: if self.rot % 2 == 1 { pt(p.size.y, p.size.x) } else { p.size },
                shape: p.shape,
                drill: p.drill,
                // Mirroring a bottom-side footprint turns the angle the other way.
                angle: if self.bottom { -p.angle } else { p.angle },
                back: p.back,
                corner: p.corner,
            })
            .collect();
        for p in pads.iter_mut() {
            p.pos = pt((p.pos.x * 1000.0).round() / 1000.0, (p.pos.y * 1000.0).round() / 1000.0);
        }
        let silk: Vec<(Pt, Pt)> = self.silk.iter().map(|(a, b)| (self.to_local(*a), self.to_local(*b))).collect();
        let mut half = pt(0.0, 0.0);
        if !self.court.is_empty() {
            for c in &self.court {
                let l = self.to_local(*c);
                half = pt(half.x.max(l.x.abs()), half.y.max(l.y.abs()));
            }
        } else {
            for p in &pads {
                half = pt(half.x.max(p.pos.x.abs() + p.size.x / 2.0 + 0.25), half.y.max(p.pos.y.abs() + p.size.y / 2.0 + 0.25));
            }
        }
        FootprintDef { name: self.lib_name.clone(), pads, court: half, silk }
    }

    fn model(&self, fp: &FootprintDef) -> Model3d {
        let smd = fp.pads.iter().all(|p| p.drill <= 0.0);
        let name = self.lib_name.to_uppercase();
        let des = self.reference.to_uppercase();
        let two = fp.pads.len() == 2;
        let (w, l) = (fp.court.x * 2.0 * 0.8, fp.court.y * 2.0 * 0.8);
        let kind = if name.contains("LED") {
            BodyKind::Led
        } else if name.contains("PINHEADER") || name.contains("PINSOCKET") || name.contains("HEADER") {
            BodyKind::Header
        } else if two && smd {
            BodyKind::Chip
        } else if two && name.contains("AXIAL") {
            BodyKind::Cylinder
        } else {
            BodyKind::Block
        };
        let h = if kind == BodyKind::Chip {
            0.6
        } else if smd {
            1.2
        } else if des.starts_with('J') {
            6.0
        } else {
            4.0
        };
        let color = if des.starts_with('C') && kind == BodyKind::Chip {
            [176, 140, 96]
        } else if des.starts_with('J') {
            [235, 235, 225]
        } else {
            [34, 34, 38]
        };
        // Two-pad chips are described as (width across, length along the pads).
        let size = if kind == BodyKind::Chip { [l.min(w).max(0.3), w.max(l), h] } else { [w.max(0.5), l.max(0.5), h] };
        Model3d { kind, size, color }
    }
}

fn pad_shape(s: &str) -> PadShape {
    match s {
        "circle" => PadShape::Round,
        "oval" => PadShape::Oval,
        _ => PadShape::Rect,
    }
}

fn copper_layer(name: &str, inner_map: &HashMap<String, Layer>) -> Option<Layer> {
    match name {
        "F.Cu" => Some(Layer::TopCu),
        "B.Cu" => Some(Layer::BotCu),
        n => inner_map.get(n).copied(),
    }
}

// ---------------------------------------------------------------- the importer

struct SymInst {
    lib_key: String,
    sheet: Id,
    pos: Pt,
    rot: u8,
    mirror: bool,
    unit: u32,
    reference: String,
    value: String,
    path: String,
    in_bom: bool,
    on_board: bool,
    dnp: bool,
    props: Vec<(String, String)>,
    datasheet: String,
    ref_at: Option<Pt>,
    val_at: Option<Pt>,
    hide: u8,
    text_size: f32,
    file: PathBuf,
}

struct Importer<'a> {
    lib: &'a Library,
    doc: Document,
    report: ImportReport,
    counts: Counts,
    files: HashMap<PathBuf, Sx>,
    libsyms: HashMap<PathBuf, HashMap<String, KLibSym>>,
    root_uuid: String,
    /// KiCad 6 keeps every symbol's per-instance reference in the root file.
    legacy_refs: HashMap<String, (String, u32)>,
    insts: Vec<SymInst>,
    labels_hidden_power: usize,
    /// KiCad inner copper layer name → CADCraft layer.
    inner_map: HashMap<String, Layer>,
    /// Board offset (mm) subtracted so the outline starts at (0, 0).
    off: (f64, f64),
    /// Net names that are the same signal through buses.
    aliases: Vec<(String, String)>,
}

/// Find the KiCad files that belong together, whichever one was given.
pub fn project_files(path: &Path) -> Result<(String, Option<PathBuf>, Option<PathBuf>, Option<PathBuf>), String> {
    let (dir, stem) = if path.is_dir() {
        let mut found = None;
        for ext in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
            if let Ok(rd) = std::fs::read_dir(path) {
                let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == ext).unwrap_or(false)).collect();
                v.sort();
                if let Some(p) = v.first() {
                    found = Some(p.file_stem().unwrap().to_string_lossy().to_string());
                    break;
                }
            }
        }
        (path.to_path_buf(), found.ok_or_else(|| format!("No KiCad project (.kicad_pro, .kicad_sch or .kicad_pcb) found in {}", path.display()))?)
    } else {
        let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        if !matches!(ext.as_str(), "kicad_pro" | "kicad_sch" | "kicad_pcb") {
            return Err(format!("{} is not a KiCad file. Choose a .kicad_pro, .kicad_sch or .kicad_pcb file, or the project folder.", path.display()));
        }
        (path.parent().map(|p| p.to_path_buf()).unwrap_or_default(), path.file_stem().unwrap_or_default().to_string_lossy().to_string())
    };
    let f = |ext: &str| {
        let p = dir.join(format!("{}.{}", stem, ext));
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    };
    let (pro, sch, pcb) = (f("kicad_pro"), f("kicad_sch"), f("kicad_pcb"));
    if sch.is_none() && pcb.is_none() {
        return Err(format!("Found the project {} but neither {}.kicad_sch nor {}.kicad_pcb next to it.", stem, stem, stem));
    }
    Ok((stem, pro, sch, pcb))
}

/// Import a KiCad project. `path` can be the `.kicad_pro`, `.kicad_sch` or `.kicad_pcb`
/// file, or the folder that holds them.
pub fn import(path: &Path, lib: &Library) -> Result<(Document, ImportReport), String> {
    let (stem, pro, sch, pcb) = project_files(path)?;
    let mut doc = Document::new(&stem, 50.0, 40.0, 2);
    doc.sheets.clear();
    let mut im = Importer {
        lib,
        doc,
        report: ImportReport { project: stem.clone(), ..Default::default() },
        counts: Counts::default(),
        files: HashMap::new(),
        libsyms: HashMap::new(),
        root_uuid: String::new(),
        legacy_refs: HashMap::new(),
        insts: vec![],
        labels_hidden_power: 0,
        inner_map: HashMap::new(),
        off: (0.0, 0.0),
        aliases: vec![],
    };

    // Board first: symbols are matched to their footprints while the parts are made.
    let board_sx = match &pcb {
        Some(p) => Some(im.load(p)?),
        None => None,
    };
    let fps = match &board_sx {
        Some(b) => im.read_board_shape(b),
        None => vec![],
    };
    match &sch {
        Some(s) => {
            im.read_schematic(s)?;
        }
        None => {
            im.report.notes.push("There is no schematic file, so every footprint was given a simple box symbol on a sheet called \"Board parts\" that keeps its connections.".into());
            let id = im.doc.new_id();
            im.doc.sheets.push(Sheet { id, name: "Board parts".into(), parent: None, wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] });
        }
    }
    let kicad_to_ours = im.build_components(&fps);
    if let Some(b) = &board_sx {
        im.read_copper(b, &kicad_to_ours);
    }
    if let Some(p) = &pro {
        im.read_rules(p, &kicad_to_ours);
    }
    if pcb.is_none() {
        im.report.notes.push("There is no board file, so the parts are not placed on a board yet. Use \"Update board from schematic\" to lay them out.".into());
    }
    im.finish();
    Ok((im.doc, im.report))
}

impl<'a> Importer<'a> {
    fn load(&mut self, p: &Path) -> Result<Sx, String> {
        let key = p.to_path_buf();
        if let Some(s) = self.files.get(&key) {
            return Ok(s.clone());
        }
        let text = std::fs::read_to_string(p).map_err(|e| format!("Could not read {}: {}", p.display(), e))?;
        if !text.trim_start().starts_with('(') {
            return Err(format!("{} is in the old KiCad 5 format. Open it once in KiCad 6 or newer and save it, then import again.", p.display()));
        }
        let sx = parse_sx(&text).map_err(|e| format!("{} could not be read: {}", p.display(), e))?;
        self.files.insert(key, sx.clone());
        Ok(sx)
    }

    // ------------------------------------------------------------ schematic

    fn read_schematic(&mut self, root_file: &Path) -> Result<(), String> {
        let root = self.load(root_file)?;
        self.root_uuid = root.s("uuid").unwrap_or("").to_string();
        if let Some(si) = root.get("symbol_instances") {
            for p in si.all("path") {
                let r = p.s("reference").unwrap_or("").to_string();
                let u = p.get("unit").map(|u| u.num(1) as u32).unwrap_or(1);
                self.legacy_refs.insert(p.at(1).unwrap_or("").to_string(), (r, u));
            }
        }
        self.walk_sheet(root_file, "", "", None, "Main", 0)?;
        self.apply_aliases();
        Ok(())
    }

    /// Give every set of names that KiCad treats as one signal (through buses) a single name.
    fn apply_aliases(&mut self) {
        if self.aliases.is_empty() {
            return;
        }
        let mut idx: HashMap<String, usize> = HashMap::new();
        let mut names: Vec<String> = vec![];
        let mut dsu = netlist::Dsu::new(0);
        let mut id_of = |n: &str, idx: &mut HashMap<String, usize>, names: &mut Vec<String>, dsu: &mut netlist::Dsu| -> usize {
            if let Some(i) = idx.get(n) {
                return *i;
            }
            let i = dsu.push();
            idx.insert(n.to_string(), i);
            names.push(n.to_string());
            i
        };
        for (a, b) in std::mem::take(&mut self.aliases) {
            let ia = id_of(&a, &mut idx, &mut names, &mut dsu);
            let ib = id_of(&b, &mut idx, &mut names, &mut dsu);
            dsu.union(ia, ib);
        }
        // The canonical name: the least nested one (global / top-level), then the shortest.
        let mut best: HashMap<usize, String> = HashMap::new();
        for (i, n) in names.iter().enumerate() {
            let r = dsu.find(i);
            let better = match best.get(&r) {
                None => true,
                Some(b) => (n.matches('/').count(), n.len(), n) < (b.matches('/').count(), b.len(), b),
            };
            if better {
                best.insert(r, n.clone());
            }
        }
        let canon: HashMap<String, String> = names.iter().enumerate().map(|(i, n)| (n.clone(), best[&dsu.find(i)].clone())).collect();
        for sh in self.doc.sheets.iter_mut() {
            for l in sh.labels.iter_mut() {
                if let Some(c) = canon.get(&l.name) {
                    l.name = c.clone();
                }
            }
        }
    }

    fn walk_sheet(&mut self, file: &Path, chain: &str, name_path: &str, parent: Option<Id>, name: &str, depth: usize) -> Result<(), String> {
        if depth > 16 {
            self.report.notes.push(format!("Stopped following sub-sheets below \"{}\": the hierarchy is deeper than 16 levels (or refers to itself).", name));
            return Ok(());
        }
        let sx = match self.load(file) {
            Ok(s) => s,
            Err(e) => {
                self.report.notes.push(format!("Sheet \"{}\" was skipped: {}", name, e));
                return Ok(());
            }
        };
        if !self.libsyms.contains_key(file) {
            let l = parse_lib_symbols(&sx);
            self.libsyms.insert(file.to_path_buf(), l);
        }
        let sid = self.doc.new_id();
        let mut sheet = Sheet { id: sid, name: name.to_string(), parent, wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] };
        self.report.sheets += 1;
        // Page size
        if let Some(p) = sx.get("paper") {
            let (w, h) = match p.at(1).unwrap_or("A4") {
                "A5" => (210.0, 148.0),
                "A4" => (297.0, 210.0),
                "A3" => (420.0, 297.0),
                "A2" => (594.0, 420.0),
                "A1" => (841.0, 594.0),
                "A0" => (1189.0, 841.0),
                "A" | "USLetter" => (279.4, 215.9),
                "B" | "USLedger" => (431.8, 279.4),
                "USLegal" => (355.6, 215.9),
                "C" => (558.8, 431.8),
                "D" => (863.6, 558.8),
                "E" => (1117.6, 863.6),
                "User" => (p.num(2), p.num(3)),
                _ => (297.0, 210.0),
            };
            let (w, h) = if p.flag("portrait") { (h, w) } else { (w, h) };
            self.doc.pages.insert(sid, spt(w, h));
        }

        // Wires and junctions
        let mut segs: Vec<(Pt, Pt)> = vec![];
        for w in sx.all("wire") {
            let p = pts_of(w);
            for k in 1..p.len() {
                let (a, b) = (spt(p[k - 1].0, p[k - 1].1), spt(p[k].0, p[k].1));
                if !a.near(b, 0.001) {
                    segs.push((a, b));
                }
            }
        }
        // Buses are not drawn, but they carry signals between sheets: work out which bus
        // members are the same signal so their net labels can be joined.
        let mut bus_segs: Vec<(Pt, Pt)> = vec![];
        for w in sx.all("bus") {
            let p = pts_of(w);
            for k in 1..p.len() {
                bus_segs.push((spt(p[k - 1].0, p[k - 1].1), spt(p[k].0, p[k].1)));
            }
        }
        if !bus_segs.is_empty() {
            self.counts.add("bus");
        }
        let mut bdsu = netlist::Dsu::new(bus_segs.len());
        for i in 0..bus_segs.len() {
            for j in i + 1..bus_segs.len() {
                let (a, b) = bus_segs[i];
                let (c, d) = bus_segs[j];
                if [c, d].iter().any(|p| dist_pt_seg(*p, a, b) < 0.01) || [a, b].iter().any(|p| dist_pt_seg(*p, c, d) < 0.01) {
                    bdsu.union(i, j);
                }
            }
        }
        let group_at = |p: Pt, d: &mut netlist::Dsu| -> Option<usize> { bus_segs.iter().position(|(a, b)| dist_pt_seg(p, *a, *b) < 0.01).map(|i| d.find(i)) };
        let mut bus_labels: Vec<(Pt, Vec<String>)> = vec![];
        let junctions: Vec<Pt> = sx.all("junction").filter_map(|j| j.xya("at")).map(|(x, y, _)| spt(x, y)).collect();
        // A junction dot on a wire's middle joins it: split the wire there.
        for j in &junctions {
            let mut k = 0;
            while k < segs.len() {
                let (a, b) = segs[k];
                if !a.near(*j, 0.01) && !b.near(*j, 0.01) && dist_pt_seg(*j, a, b) < 0.01 {
                    segs[k] = (a, *j);
                    segs.push((*j, b));
                }
                k += 1;
            }
        }
        for (a, b) in segs {
            let id = self.doc.new_id();
            sheet.wires.push(Wire { id, a, b });
        }
        for nc in sx.all("no_connect") {
            if let Some((x, y, _)) = nc.xya("at") {
                let id = self.doc.new_id();
                sheet.noconnects.push(NoConnect { id, pos: spt(x, y) });
            }
        }
        let is_bus_name = |n: &str| (n.contains('[') && n.contains("..")) || (n.contains('{') && n.contains('}'));
        for (kind, global) in [("label", false), ("global_label", true), ("hierarchical_label", false)] {
            for l in sx.all(kind) {
                let (Some(n), Some((x, y, ang))) = (l.at(1), l.xya("at")) else { continue };
                let n = clean_name(n);
                let style = match kind {
                    "label" => LABEL_TEXT,
                    "global_label" => LABEL_GLOBAL,
                    _ => LABEL_SHEET,
                };
                let angle = ((ang.round() as i64).rem_euclid(360) as u16 + 45) / 90 % 4 * 90;
                if is_bus_name(&n) {
                    if let Some(members) = bus_members(&n) {
                        let scoped: Vec<String> = members.iter().map(|m| if global || name_path.is_empty() { m.clone() } else { format!("{}{}", name_path, m) }).collect();
                        if global && !name_path.is_empty() {
                            // Members of a global bus are global signals.
                            for m in &members {
                                self.aliases.push((format!("{}{}", name_path, m), m.clone()));
                            }
                        }
                        bus_labels.push((spt(x, y), scoped));
                    } else {
                        self.counts.add("bus label");
                    }
                    continue;
                }
                let full = if global || name_path.is_empty() { n.clone() } else { format!("{}{}", name_path, n) };
                let id = self.doc.new_id();
                let shown = if full != n { n } else { String::new() };
                sheet.labels.push(NetLabel { id, pos: spt(x, y), name: full, style, angle, shown });
            }
        }
        // Several labels on one bus name the same signals (member by member, in order).
        let mut group_label: HashMap<usize, Vec<String>> = HashMap::new();
        for (p, members) in &bus_labels {
            if let Some(g) = group_at(*p, &mut bdsu) {
                match group_label.get(&g) {
                    Some(first) => {
                        for (a, b) in first.iter().zip(members) {
                            self.aliases.push((a.clone(), b.clone()));
                        }
                    }
                    None => {
                        group_label.insert(g, members.clone());
                    }
                }
            }
        }
        for t in sx.all("text") {
            if let (Some(s), Some((x, y, _))) = (t.at(1), t.xya("at")) {
                let id = self.doc.new_id();
                sheet.texts.push(SheetText { id, pos: spt(x, y), text: s.to_string() });
            }
        }
        for t in sx.all("text_box") {
            if let (Some(s), Some((x, y, _))) = (t.at(1), t.xya("at").or(t.xya("start"))) {
                let id = self.doc.new_id();
                sheet.texts.push(SheetText { id, pos: spt(x, y + 2.0), text: s.to_string() });
            }
        }

        // Symbols
        let file_key = file.to_path_buf();
        for s in sx.all("symbol") {
            let lib_id = s.s("lib_id").unwrap_or("").to_string();
            let lib_key = s.s("lib_name").map(|x| x.to_string()).unwrap_or_else(|| lib_id.clone());
            let Some(ls) = self.libsyms.get(&file_key).and_then(|m| m.get(&lib_key)) else {
                self.counts.add("unknown symbol");
                continue;
            };
            let value = s.prop("Value").unwrap_or("").to_string();
            if lib_id.ends_with("PWR_FLAG") || (ls.power && value == "PWR_FLAG") {
                continue;
            }
            let (x, y, a) = s.xya("at").unwrap_or_default();
            let (rot, mirror) = sym_orient(a, s.s("mirror"));
            let uuid = s.s("uuid").unwrap_or("").to_string();
            let mut unit = s.get("unit").map(|u| u.num(1) as u32).unwrap_or(1);
            let mut reference = s.prop("Reference").unwrap_or("?").to_string();
            // Per-instance designators (a sheet used twice has different names in each copy).
            let full = format!("/{}{}", self.root_uuid, chain);
            let mut found = false;
            if let Some(inst) = s.get("instances") {
                let paths: Vec<&Sx> = inst.all("project").flat_map(|p| p.all("path")).collect();
                let pick = paths.iter().find(|p| p.at(1) == Some(full.as_str())).or_else(|| if chain.is_empty() { None } else { paths.iter().find(|p| p.at(1).map(|x| x.ends_with(chain)).unwrap_or(false)) }).or_else(|| paths.first());
                if let Some(p) = pick {
                    if let Some(r) = p.s("reference") {
                        reference = r.to_string();
                        found = true;
                    }
                    if let Some(u) = p.get("unit") {
                        unit = u.num(1) as u32;
                    }
                }
            }
            if !found {
                if let Some((r, u)) = self.legacy_refs.get(&format!("{}/{}", chain, uuid)) {
                    reference = r.clone();
                    unit = *u;
                }
            }
            let pos = spt(x, y);
            // KiCad keeps a field's own angle; it is drawn turned a quarter more when the
            // symbol itself stands at 90° or 270° (so a field at 90° on a symbol at 90° reads
            // horizontally). The font size is the letter height in mm.
            let sym_quarter = ((a.round() as i64).rem_euclid(180)) == 90;
            let text_at = |key: &str| -> (Option<Pt>, bool, bool, f32) {
                match s.prop_node(key) {
                    Some(p) => {
                        let xya = p.xya("at");
                        let at = xya.map(|(px, py, _)| spt(px, py) - pos);
                        let fq = xya.map(|(_, _, fa)| (fa.round() as i64).rem_euclid(180) == 90).unwrap_or(false);
                        let size = p.get("effects").and_then(|e| e.get("font")).and_then(|f| f.get("size")).map(|z| z.num(2).max(z.num(1))).unwrap_or(1.27);
                        (at, p.hidden(), fq != sym_quarter, su(size))
                    }
                    None => (None, true, false, 0.0),
                }
            };
            let (ref_at, ref_hidden, ref_vert, ref_size) = text_at("Reference");
            let (val_at, val_hidden, val_vert, val_size) = text_at("Value");
            let text_size = if ref_size > 0.0 { ref_size } else { val_size };
            let std_keys = ["Reference", "Value", "Footprint", "Datasheet", "Description"];
            let props: Vec<(String, String)> = s
                .all("property")
                .filter_map(|p| Some((p.at(1)?.to_string(), p.at(2)?.to_string())))
                .filter(|(k, v)| !std_keys.contains(&k.as_str()) && !k.starts_with("ki_") && !v.is_empty() && !k.starts_with("Sim."))
                .collect();
            self.insts.push(SymInst {
                lib_key,
                sheet: sid,
                pos,
                rot,
                mirror,
                unit,
                reference,
                value,
                path: format!("{}/{}", chain, uuid),
                in_bom: s.yes("in_bom").unwrap_or(true),
                on_board: s.yes("on_board").unwrap_or(true),
                dnp: s.yes("dnp").unwrap_or(false),
                props,
                datasheet: s.prop("Datasheet").filter(|d| *d != "~").unwrap_or("").to_string(),
                ref_at,
                val_at,
                hide: (ref_hidden as u8) | ((val_hidden as u8) << 1) | if ref_vert { TEXT_REF_VERT } else { 0 } | if val_vert { TEXT_VAL_VERT } else { 0 },
                text_size,
                file: file_key.clone(),
            });
            self.report.symbols += 1;
        }

        // Sub-sheets: a label at each sheet pin connects the parent wire to the child's
        // hierarchical label of the same name.
        let mut children = vec![];
        let mut used_names: HashSet<String> = HashSet::new();
        for sh in sx.all("sheet") {
            let cname = sh.prop("Sheetname").or(sh.prop("Sheet name")).unwrap_or("Sheet").to_string();
            let cfile = sh.prop("Sheetfile").or(sh.prop("Sheet file")).unwrap_or("").to_string();
            let cuuid = sh.s("uuid").unwrap_or("").to_string();
            let mut shown = cname.clone();
            let mut k = 2;
            while !used_names.insert(shown.clone()) {
                shown = format!("{} ({})", cname, k);
                k += 1;
            }
            let child_path = format!("{}{}/", name_path, shown);
            for p in sh.all("pin") {
                if let (Some(pn), Some((x, y, pang))) = (p.at(1), p.xya("at")) {
                    let pn = clean_name(pn);
                    if is_bus_name(&pn) {
                        // A bus sheet pin joins the child's bus members to the parent bus's
                        // members position by position (KiCad's rule for vector buses).
                        if let Some(members) = bus_members(&pn) {
                            let parent: Vec<String> = match group_at(spt(x, y), &mut bdsu).and_then(|g| group_label.get(&g)) {
                                Some(l) => l.clone(),
                                None => members.iter().map(|m| format!("{}{}", name_path, m)).collect(),
                            };
                            for (m, pm) in members.iter().zip(parent.iter()) {
                                self.aliases.push((format!("{}{}", child_path, m), pm.clone()));
                            }
                        }
                        continue;
                    }
                    let id = self.doc.new_id();
                    // A sheet pin sits on the sheet's edge facing out; its name reads into the box.
                    let angle = (((pang.round() as i64).rem_euclid(360) as u16 + 45) / 90 % 4 * 90 + 180) % 360;
                    sheet.labels.push(NetLabel { id, pos: spt(x, y), name: format!("{}{}", child_path, pn), style: LABEL_SHEET, angle, shown: pn.clone() });
                }
            }
            if let Some((x, y, _)) = sh.xya("at") {
                let id = self.doc.new_id();
                sheet.texts.push(SheetText { id, pos: spt(x, y - 1.0), text: format!("Sheet: {}  (open it from the sheet tabs)", shown) });
            }
            let cpath = file.parent().map(|d| d.join(&cfile)).unwrap_or_else(|| PathBuf::from(&cfile));
            children.push((cpath, format!("{}/{}", chain, cuuid), child_path, shown));
        }
        self.doc.sheets.push(sheet);
        for (cpath, cchain, cpathname, cname) in children {
            self.walk_sheet(&cpath, &cchain, &cpathname, Some(sid), &cname, depth + 1)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------ board shape and footprints

    /// Copper layer mapping, stackup, outline and footprints. Returns the footprints.
    fn read_board_shape(&mut self, b: &Sx) -> Vec<KFp> {
        // Copper layers
        let mut copper: Vec<String> = vec![];
        if let Some(ls) = b.get("layers") {
            for l in ls.list().iter().skip(1) {
                if let Some(n) = l.at(1) {
                    if n.ends_with(".Cu") {
                        copper.push(n.to_string());
                    }
                }
            }
        }
        let n = copper.len().max(2);
        let ours: u8 = if n <= 2 { 2 } else if n <= 4 { 4 } else { 6 };
        let mut inner_map: HashMap<String, Layer> = HashMap::new();
        let inner = [Layer::In1, Layer::In2, Layer::In3, Layer::In4];
        let kic_inner: Vec<&String> = copper.iter().filter(|c| c.starts_with("In")).collect();
        for (i, c) in kic_inner.iter().enumerate() {
            if i < inner.len() && i < (ours as usize - 2) {
                inner_map.insert((*c).clone(), inner[i]);
            }
        }
        if n > 6 {
            self.report.notes.push(format!("The board has {} copper layers; CADCraft supports up to 6, so copper on the inner layers beyond the 4th was left out.", n));
        }
        self.inner_map = inner_map;
        self.doc.board.copper_layers = ours;
        self.doc.board.thickness = b.get("general").and_then(|g| g.get("thickness")).map(|t| t.num(1) as f32).unwrap_or(1.6);
        self.doc.board.stack = Board::default_stack(ours);
        if let Some(st) = b.get("setup").and_then(|s| s.get("stackup")) {
            let mut stack: Vec<StackLayer> = vec![];
            for l in st.all("layer") {
                let typ = l.s("type").unwrap_or("");
                let th = l.get("thickness").map(|t| t.num(1)).unwrap_or(0.0) as f32;
                if typ == "copper" {
                    let i = stack.len();
                    stack.push(StackLayer { name: if i == 0 { "Top".into() } else { format!("Inner {}", i) }, copper_oz: ((th / 0.035) * 4.0).round() / 4.0, dielectric_mm: 0.0, er: 4.5 });
                } else if (typ.contains("core") || typ.contains("prepreg") || typ.contains("dielectric")) && !stack.is_empty() {
                    let last = stack.last_mut().unwrap();
                    last.dielectric_mm += th;
                    if let Some(e) = l.get("epsilon_r") {
                        last.er = e.num(1) as f32;
                    }
                }
            }
            if stack.len() == ours as usize {
                if let Some(l) = stack.last_mut() {
                    l.name = "Bottom".into();
                    l.dielectric_mm = 0.0;
                }
                for l in stack.iter_mut() {
                    if l.copper_oz <= 0.0 {
                        l.copper_oz = 1.0;
                    }
                }
                self.doc.board.stack = stack;
            }
        }

        // Board outline from Edge.Cuts (board drawings and footprint drawings).
        let mut edge: Vec<Vec<(f64, f64)>> = vec![];
        for g in b.list() {
            if g.head().starts_with("gr_") && layer_of(g) == "Edge.Cuts" {
                edge.extend(shape_segments(g));
            }
        }
        let fp_nodes: Vec<&Sx> = b.all("footprint").chain(b.all("module")).collect();
        for f in &fp_nodes {
            let (fx, fy, fa) = f.xya("at").unwrap_or_default();
            for g in f.list() {
                if g.head().starts_with("fp_") && layer_of(g) == "Edge.Cuts" {
                    for seg in shape_segments(g) {
                        edge.push(seg.iter().map(|(x, y)| {
                            let (rx, ry) = rot_deg(*x, *y, fa);
                            (fx + rx, fy + ry)
                        }).collect());
                    }
                }
            }
        }
        let loops = chain_loops(&edge);
        let mut outline: Vec<(f64, f64)> = loops.iter().max_by(|a, b| loop_area(a).abs().partial_cmp(&loop_area(b).abs()).unwrap()).cloned().unwrap_or_default();
        if loops.len() > 1 {
            self.report.notes.push(format!("The board outline has {} inner cut-out(s); only the outer shape was kept.", loops.len() - 1));
        }
        // Footprints
        let mut fps: Vec<KFp> = vec![];
        let mut fp_bb = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let nets = net_table(b);
        for f in &fp_nodes {
            let (fx, fy, fa) = f.xya("at").unwrap_or_default();
            fp_bb = (fp_bb.0.min(fx), fp_bb.1.min(fy), fp_bb.2.max(fx), fp_bb.3.max(fy));
            let _ = &nets;
        }
        if outline.len() < 3 {
            if fp_bb.0 <= fp_bb.2 {
                let m = 3.0;
                outline = vec![(fp_bb.0 - m, fp_bb.1 - m), (fp_bb.2 + m, fp_bb.1 - m), (fp_bb.2 + m, fp_bb.3 + m), (fp_bb.0 - m, fp_bb.3 + m)];
            } else {
                outline = vec![(0.0, 0.0), (50.0, 0.0), (50.0, 40.0), (0.0, 40.0)];
            }
            self.report.notes.push("No closed board outline was found on Edge.Cuts, so a rectangle around the parts was used. Draw the real shape with the Outline tool.".into());
        }
        if outline.len() > 3 && outline.first() == outline.last() {
            outline.pop();
        }
        // Move the board so its outline starts at (0, 0).
        let minx = outline.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let miny = outline.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        self.off = (minx, miny);
        self.doc.board.outline = outline.iter().map(|p| self.bp(p.0, p.1)).collect();

        for f in fp_nodes {
            if let Some(k) = self.read_footprint(f, &nets) {
                fps.push(k);
            }
        }
        self.report.footprints = fps.len();
        fps
    }

    fn bp(&self, x: f64, y: f64) -> Pt {
        pt(mm(x - self.off.0), mm(y - self.off.1))
    }

    fn read_footprint(&mut self, f: &Sx, nets: &HashMap<String, String>) -> Option<KFp> {
        let (fx, fy, fa) = f.xya("at").unwrap_or_default();
        let bottom = layer_of(f) == "B.Cu";
        let q = ((fa / 90.0).round() as i64).rem_euclid(4) as u8;
        let odd_rotation = ((fa / 90.0) - (fa / 90.0).round()).abs() > 1e-6;
        let off = self.off;
        let to_world = move |x: f64, y: f64| -> Pt {
            let (rx, ry) = rot_deg(x, y, fa);
            pt(mm(fx + rx - off.0), mm(fy + ry - off.1))
        };
        let text = |kind: &str| -> String {
            f.prop(if kind == "reference" { "Reference" } else { "Value" })
                .map(|s| s.to_string())
                .or_else(|| f.all("fp_text").find(|t| t.at(1) == Some(kind)).and_then(|t| t.at(2)).map(|s| s.to_string()))
                .unwrap_or_default()
        };
        let reference = text("reference");
        let value = text("value");
        let attr = f.get("attr");
        let has = |a: &str| attr.map(|x| x.flag(a)).unwrap_or(false);
        let mut pads = vec![];
        for p in f.all("pad") {
            let num = p.at(1).unwrap_or("").to_string();
            let typ = p.at(2).unwrap_or("smd");
            let shape = pad_shape(p.at(3).unwrap_or("rect"));
            // Rounded rectangles keep their corner radius (a fraction of the shorter side).
            let corner = if p.at(3) == Some("roundrect") { p.get("roundrect_rratio").map(|r| r.num(1)).unwrap_or(0.25).clamp(0.0, 0.5) as f32 } else { 0.0 };
            let (px, py, pa) = p.xya("at").unwrap_or_default();
            let size = p.get("size").map(|s| (s.num(1), s.num(2))).unwrap_or((1.0, 1.0));
            let drill = match p.get("drill") {
                Some(d) => {
                    if d.at(1) == Some("oval") {
                        d.num(2).min(d.num(3))
                    } else {
                        d.num(1)
                    }
                }
                None => 0.0,
            };
            // Pad angles in the file are the pad's angle on the board (footprint rotation included).
            let quarter = ((pa / 90.0).round() as i64).rem_euclid(2);
            let residual = pa - 90.0 * (pa / 90.0).round();
            let odd_angle = residual.abs() > 1e-4 && shape != PadShape::Round;
            let layers: Vec<&str> = p.get("layers").map(|l| l.list().iter().skip(1).filter_map(|x| if let Sx::Atom(a) = x { Some(a.as_str()) } else { None }).collect()).unwrap_or_default();
            let on_f = layers.iter().any(|l| *l == "F.Cu" || *l == "*.Cu" || *l == "F&B.Cu");
            let on_b = layers.iter().any(|l| *l == "B.Cu" || *l == "*.Cu" || *l == "F&B.Cu");
            let back = (typ == "smd" || typ == "connect") && if bottom { on_f && !on_b } else { on_b && !on_f };
            let (w, h) = if quarter == 1 { (size.1, size.0) } else { size };
            let mut size = pt(mm(w), mm(h));
            let net = p.get("net").map(|n| if n.list().len() >= 3 { n.at(2).unwrap_or("").to_string() } else { let a = n.at(1).unwrap_or(""); nets.get(a).cloned().unwrap_or_else(|| a.to_string()) }).unwrap_or_default();
            let (mut num, mut drill_v) = (num, drill as f32);
            if typ == "np_thru_hole" {
                // A plain hole: keep it for the drill file, as a pad no bigger than the hole.
                num = String::new();
                size = pt(drill_v, drill_v);
            }
            if typ == "smd" || typ == "connect" {
                drill_v = 0.0;
            }
            if back {
                self.counts.add("back pad");
            }
            pads.push(KPad { num, world: to_world(px, py), size, shape, drill: mm(drill_v as f64), net, angle: if odd_angle { residual as f32 } else { 0.0 }, back, corner });
        }
        // A copper pad without a number that overlaps a numbered pad is part of that pad's
        // shape (KiCad builds odd-shaped pads this way): it takes the same number and net.
        for i in 0..pads.len() {
            if !pads[i].num.is_empty() || pads[i].drill > 0.0 && pads[i].size.x <= pads[i].drill + 1e-3 {
                continue;
            }
            let a = Bx::around(pads[i].world, pads[i].size * 0.5);
            // Of the pads it touches, the one whose centre is nearest is its host.
            let host = pads
                .iter()
                .enumerate()
                .filter(|(j, q)| *j != i && !q.num.is_empty() && dist_box_box(&a, &Bx::around(q.world, q.size * 0.5)) <= 0.0)
                .min_by(|(_, p), (_, q)| p.world.dist(pads[i].world).partial_cmp(&q.world.dist(pads[i].world)).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, q)| (q.num.clone(), q.net.clone()));
            if let Some((n, net)) = host {
                pads[i].num = n;
                if pads[i].net.is_empty() {
                    pads[i].net = net;
                }
            }
        }
        let mut silk = vec![];
        let mut court = vec![];
        for g in f.list() {
            if !g.head().starts_with("fp_") || g.head() == "fp_text" {
                continue;
            }
            let l = layer_of(g);
            let is_silk = l == "F.SilkS" || l == "B.SilkS" || l == "F.Silkscreen" || l == "B.Silkscreen";
            let is_court = l == "F.CrtYd" || l == "B.CrtYd" || l == "F.Courtyard" || l == "B.Courtyard";
            if !is_silk && !is_court {
                continue;
            }
            for seg in shape_segments(g) {
                let w: Vec<Pt> = seg.iter().map(|(x, y)| to_world(*x, *y)).collect();
                if is_silk {
                    for k in 1..w.len() {
                        silk.push((w[k - 1], w[k]));
                    }
                } else {
                    court.extend(w);
                }
            }
        }
        if odd_rotation {
            self.counts.add("odd footprint angle");
        }
        let lib_name = f.at(1).unwrap_or("").rsplit(':').next().unwrap_or("").to_string();
        let props = f.all("property").filter_map(|p| Some((p.at(1)?.to_string(), p.at(2)?.to_string()))).filter(|(k, v)| !["Reference", "Value", "Footprint", "Datasheet", "Description"].contains(&k.as_str()) && !v.is_empty()).collect();
        // The designator as printed: only when it is on a silkscreen layer and not hidden.
        let label = f.prop_node("Reference").or_else(|| f.all("fp_text").find(|t| t.at(1) == Some("reference"))).and_then(|n| {
            let l = layer_of(n);
            if n.hidden() || !(l.contains("SilkS") || l.contains("Silkscreen")) {
                return None;
            }
            let (x, y, a) = n.xya("at")?;
            let size = n.get("effects").and_then(|e| e.get("font")).and_then(|f| f.get("size")).map(|s| s.num(1)).unwrap_or(1.0);
            Some((to_world(x, y), a as f32, mm(size)))
        });
        Some(KFp {
            lib_name,
            path: f.s("path").unwrap_or("").to_string(),
            reference,
            value,
            pos: self.bp(fx, fy),
            rot: q,
            bottom,
            locked: f.flag("locked") || f.yes("locked").unwrap_or(false),
            pads,
            silk,
            court,
            exclude_bom: has("exclude_from_bom") || has("board_only"),
            dnp: has("dnp"),
            odd_rotation,
            props,
            label,
        })
    }

    // ------------------------------------------------------------ parts and components

    /// Make parts and components; returns the KiCad-net → CADCraft-net map.
    fn build_components(&mut self, fps: &[KFp]) -> HashMap<String, String> {
        let by_path: HashMap<&str, usize> = fps.iter().enumerate().filter(|(_, f)| !f.path.is_empty()).map(|(i, f)| (f.path.as_str(), i)).collect();
        let by_ref: HashMap<String, usize> = fps.iter().enumerate().map(|(i, f)| (f.reference.to_uppercase(), i)).collect();
        let mut used_fp = vec![false; fps.len()];
        let mut fp_defs: HashMap<String, FootprintDef> = HashMap::new();
        let mut part_ids: HashMap<String, String> = HashMap::new();
        let mut parts: Vec<PartDef> = vec![];

        // Which unit of each designator is the main one (lowest unit present).
        let mut main_unit: HashMap<String, u32> = HashMap::new();
        for s in &self.insts {
            let e = main_unit.entry(s.reference.to_uppercase()).or_insert(s.unit);
            *e = (*e).min(s.unit);
        }
        let insts = std::mem::take(&mut self.insts);
        let mut owner_of: HashMap<String, Id> = HashMap::new();
        let mut extras: Vec<(usize, String)> = vec![];
        let mut kicad_pin_net: Vec<(String, Id, String)> = vec![];
        for (ii, s) in insts.iter().enumerate() {
            let ls = self.libsyms.get(&s.file).and_then(|m| m.get(&s.lib_key)).cloned().unwrap_or_default();
            let multi = ls.unit_count() > 1;
            let refu = s.reference.to_uppercase();
            let is_main = !multi || main_unit.get(&refu) == Some(&s.unit) && !owner_of.contains_key(&refu);
            // Footprint
            let fpi = if is_main && !ls.power {
                by_path.get(s.path.as_str()).copied().or_else(|| by_ref.get(&refu).copied().filter(|i| !used_fp[*i]))
            } else {
                None
            };
            let fdef = fpi.map(|i| {
                used_fp[i] = true;
                fps[i].footprint_def()
            });
            let fsig = fdef.as_ref().map(|f| footprint_signature(f)).unwrap_or_default();
            if let Some(f) = &fdef {
                fp_defs.entry(fsig.clone()).or_insert_with(|| f.clone());
            }
            let pick = |keys: &[&str]| -> String {
                let lower: Vec<String> = keys.iter().map(|k| k.to_lowercase()).collect();
                let from_sym = s.props.iter().find(|(k, _)| lower.contains(&k.to_lowercase())).map(|(_, v)| v.clone());
                let from_fp = fpi.and_then(|i| fps[i].props.iter().find(|(k, _)| lower.contains(&k.to_lowercase())).map(|(_, v)| v.clone()));
                from_sym.or(from_fp).unwrap_or_default()
            };
            let mpn = pick(&["MPN", "Manufacturer_Part_Number", "Manufacturer Part Number", "MFR Part #", "Mfr. Part #", "PartNumber", "Part Number", "MFG Part #", "MP"]);
            let mfr = pick(&["Manufacturer", "MFR", "Mfr", "Manufacturer_Name", "MANUFACTURER"]);
            let lcsc = pick(&["LCSC", "LCSC Part", "LCSC Part #", "LCSC Part Number", "JLCPCB Part #"]);
            let (supplier, supplier_pn) = if !lcsc.is_empty() {
                ("LCSC".to_string(), lcsc)
            } else {
                let dk = pick(&["Digi-Key_PN", "DigiKey", "Digikey Part Number", "DK"]);
                if !dk.is_empty() {
                    ("Digi-Key".to_string(), dk)
                } else {
                    let mo = pick(&["Mouser", "Mouser Part Number", "Mouser_PN"]);
                    if !mo.is_empty() {
                        ("Mouser".to_string(), mo)
                    } else {
                        (String::new(), String::new())
                    }
                }
            };
            let virtual_part = ls.power || (!s.on_board && !s.in_bom) || (!is_main && multi);
            let key = format!("{}|{}|{}|{}|{}|{}|{}|{}", s.lib_key, s.unit, is_main, fsig, mpn, mfr, supplier_pn, virtual_part);
            let pid = if let Some(p) = part_ids.get(&key) {
                p.clone()
            } else {
                let pid = format!("kicad:{}:{}", s.lib_key, short_hash(&key));
                let mut pins: Vec<KPin> = ls.units.get(&s.unit).map(|u| u.pins.clone()).unwrap_or_default();
                if is_main || !multi {
                    if let Some(c) = ls.units.get(&0) {
                        pins.extend(c.pins.iter().cloned());
                    }
                }
                let mut gfx: Vec<SymGfx> = ls.units.get(&0).map(|u| u.gfx.clone()).unwrap_or_default();
                if s.unit != 0 {
                    gfx.extend(ls.units.get(&s.unit).map(|u| u.gfx.clone()).unwrap_or_default());
                }
                let mut half = pt(5.0, 5.0);
                let mut grow = |p: Pt| half = pt(half.x.max(p.x.abs()), half.y.max(p.y.abs()));
                for g in &gfx {
                    match g {
                        SymGfx::Poly { pts, .. } => pts.iter().for_each(|p| grow(*p)),
                        SymGfx::Circle { c, r, .. } => {
                            grow(*c + pt(*r, *r));
                            grow(*c - pt(*r, *r));
                        }
                        SymGfx::Text { p, .. } => grow(*p),
                    }
                }
                let sym_name = s.lib_key.rsplit(':').next().unwrap_or(&s.lib_key).to_string();
                let prefix: String = s.reference.trim_end_matches('?').trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
                let footprint = if virtual_part { None } else { fdef.clone() };
                let mount = match &footprint {
                    None => Mount::Virtual,
                    Some(f) if f.pads.iter().any(|p| p.drill > 0.0 && !p.num.is_empty()) => Mount::Tht,
                    Some(_) => Mount::Smd,
                };
                let model = match (fpi, &footprint) {
                    (Some(i), Some(f)) => Some(fps[i].model(f)),
                    _ => None,
                };
                let part = PartDef {
                    id: pid.clone(),
                    name: if multi { format!("{} (unit {})", sym_name, unit_letter(s.unit)) } else { sym_name.clone() },
                    category: "Imported from KiCad".into(),
                    description: if ls.description.is_empty() { format!("{} imported from KiCad", s.lib_key) } else { ls.description.clone() },
                    prefix: if prefix.is_empty() { "U".into() } else { prefix },
                    value: s.value.clone(),
                    package: footprint.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| "—".into()),
                    mount,
                    manufacturer: mfr.clone(),
                    mpn: mpn.clone(),
                    supplier,
                    supplier_pn,
                    datasheet: s.datasheet.clone(),
                    price: 0.0,
                    stock: 0,
                    specs: vec![],
                    symbol: SymbolDef {
                        shape: SymShape::Custom,
                        half,
                        pins: pins.iter().map(|p| SymPin { num: p.num.clone(), name: p.name.clone(), pos: p.pos, dir: p.dir, len: p.len, etype: p.etype }).collect(),
                        gfx,
                        pin_text: ls.pin_text,
                    },
                    footprint,
                    model,
                    power_port: ls.power,
                    custom: true,
                };
                parts.push(part);
                part_ids.insert(key, pid.clone());
                pid
            };
            let id = self.doc.new_id();
            let mut c = Component::new(id, &pid, s.reference.clone(), s.value.clone(), s.sheet, s.pos);
            c.rot = s.rot;
            c.mirror = s.mirror;
            c.unit = if multi { s.unit.min(255) as u8 } else { 0 };
            c.ref_at = s.ref_at;
            c.val_at = s.val_at;
            c.hide_texts = s.hide;
            c.text_size = s.text_size;
            if s.ref_at.is_none() && s.val_at.is_none() {
                c.ref_at = Some(pt(0.0, -12.0));
                c.val_at = Some(pt(0.0, 12.0));
            }
            for (k, v) in &s.props {
                c.fields.insert(k.clone(), v.clone());
            }
            if s.dnp || fpi.map(|i| fps[i].dnp).unwrap_or(false) || (!s.in_bom && s.on_board) {
                c.fields.insert("DNP".into(), "yes".into());
            }
            if let Some(i) = fpi {
                let f = &fps[i];
                c.pcb = Some(PcbPlace { pos: f.pos, rot: f.rot, bottom: f.bottom, locked: f.locked, label: f.silk_label() });
                for p in &f.pads {
                    if !p.net.is_empty() && !p.num.is_empty() {
                        kicad_pin_net.push((p.net.clone(), id, p.num.clone()));
                    }
                }
            }
            if ls.power && c.value.is_empty() {
                c.value = ls.units.values().flat_map(|u| u.pins.iter()).next().map(|p| p.name.clone()).unwrap_or_default();
            }
            if multi {
                if is_main {
                    owner_of.insert(refu.clone(), id);
                } else {
                    extras.push((self.doc.components.len(), refu.clone()));
                }
            }
            // Old-style hidden power pins join the net named after the pin.
            if !ls.power {
                for p in ls.units.get(&s.unit).into_iter().chain(ls.units.get(&0)).flat_map(|u| u.pins.iter()) {
                    if p.hidden && p.etype == PinType::PowerIn && !p.name.is_empty() {
                        let wp = c.pos + (if c.mirror { p.pos.mirror_x() } else { p.pos }).rot(c.rot);
                        let lid = self.doc.new_id();
                        if let Some(sh) = self.doc.sheet_mut(s.sheet) {
                            sh.labels.push(NetLabel::new(lid, wp, p.name.clone()));
                        }
                        self.labels_hidden_power += 1;
                    }
                }
            }
            let _ = ii;
            self.doc.components.push(c);
        }
        for (idx, r) in extras {
            if let Some(o) = owner_of.get(&r) {
                self.doc.components[idx].unit_of = Some(*o);
            }
        }
        self.doc.custom_parts = parts;

        // Nets as CADCraft sees them, then the KiCad → CADCraft name map from the pads.
        let info = netlist::extract(&self.doc, self.lib);
        let mut votes: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for (kn, cid, num) in &kicad_pin_net {
            if let Some(our) = info.pin_net.get(&(*cid, num.clone())) {
                *votes.entry(kn.clone()).or_default().entry(our.clone()).or_default() += 1;
            }
        }
        if std::env::var("CADCRAFT_DEBUG").is_ok() {
            let mut split: Vec<_> = votes.iter().filter(|(_, v)| v.len() > 1).collect();
            split.sort_by_key(|(k, _)| (*k).clone());
            for (k, v) in split.iter().take(12) {
                eprintln!("   split KiCad net {:?} -> {:?}", k, v);
            }
            eprintln!("   {} KiCad nets split", split.len());
        }
        let mut map: HashMap<String, String> = votes.into_iter().map(|(k, v)| (k, v.into_iter().max_by_key(|(_, n)| *n).map(|(n, _)| n).unwrap_or_default())).collect();

        // Footprints with no schematic symbol (mounting holes, logos, test points …):
        // give them a box symbol on a "Board parts" sheet with a label per connected pad.
        let leftovers: Vec<usize> = (0..fps.len()).filter(|i| !used_fp[*i] && !fps[*i].pads.is_empty()).collect();
        let no_pads = (0..fps.len()).filter(|i| !used_fp[*i] && fps[*i].pads.is_empty()).count();
        if no_pads > 0 {
            self.report.notes.push(format!("{} footprint(s) without pads (logos, graphics) were left out.", no_pads));
        }
        if !leftovers.is_empty() {
            let sid = match self.doc.sheets.iter().find(|s| s.name == "Board parts") {
                Some(s) => s.id,
                None => {
                    let id = self.doc.new_id();
                    let parent = self.doc.sheets.first().map(|s| s.id);
                    self.doc.sheets.push(Sheet { id, name: "Board parts".into(), parent, wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] });
                    id
                }
            };
            if self.report.symbols > 0 {
                self.report.notes.push(format!("{} footprint(s) on the board had no schematic symbol; they were given box symbols on the \"Board parts\" sheet so their connections are kept.", leftovers.len()));
            }
            let mut x = 60.0;
            let mut y = 60.0;
            let mut row_h: f32 = 0.0;
            for i in leftovers {
                let f = &fps[i];
                let fd = f.footprint_def();
                let mut nums: Vec<String> = vec![];
                for p in &fd.pads {
                    if !p.num.is_empty() && !nums.contains(&p.num) {
                        nums.push(p.num.clone());
                    }
                }
                nums.sort_by(|a, b| netlist::natural_cmp(a, b));
                let h = (nums.len().max(1) as f32 * 10.0 / 2.0 + 10.0).ceil();
                let pins: Vec<SymPin> = nums.iter().enumerate().map(|(k, n)| SymPin { num: n.clone(), name: n.clone(), pos: pt(-50.0, -h + 10.0 + k as f32 * 10.0), dir: 2, len: 20.0, etype: PinType::Passive }).collect();
                let prefix: String = f.reference.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
                let pid = format!("kicad:board:{}", short_hash(&format!("{}{}", f.lib_name, footprint_signature(&fd))));
                if !self.doc.custom_parts.iter().any(|p| p.id == pid) {
                    let mount = if f.exclude_bom || nums.is_empty() { Mount::Virtual } else if fd.pads.iter().any(|p| p.drill > 0.0) { Mount::Tht } else { Mount::Smd };
                    let model = f.model(&fd);
                    self.doc.custom_parts.push(PartDef {
                        id: pid.clone(),
                        name: f.lib_name.clone(),
                        category: "Imported from KiCad".into(),
                        description: format!("Board item {} imported from KiCad", f.lib_name),
                        prefix: if prefix.is_empty() { "X".into() } else { prefix },
                        value: f.value.clone(),
                        package: fd.name.clone(),
                        mount: if mount == Mount::Virtual && !fd.pads.is_empty() { Mount::Tht } else { mount },
                        manufacturer: String::new(),
                        mpn: String::new(),
                        supplier: String::new(),
                        supplier_pn: String::new(),
                        datasheet: String::new(),
                        price: 0.0,
                        stock: 0,
                        specs: vec![],
                        symbol: SymbolDef { shape: SymShape::Box, half: pt(30.0, h), pins: pins.clone(), gfx: vec![], pin_text: 0 },
                        footprint: Some(fd.clone()),
                        model: Some(model),
                        power_port: false,
                        custom: true,
                    });
                }
                let id = self.doc.new_id();
                let pos = pt(x, y + h);
                let mut c = Component::new(id, &pid, if f.reference.is_empty() { "X?".into() } else { f.reference.clone() }, f.value.clone(), sid, pos);
                c.pcb = Some(PcbPlace { pos: f.pos, rot: f.rot, bottom: f.bottom, locked: f.locked, label: f.silk_label() });
                if f.exclude_bom {
                    c.fields.insert("DNP".into(), "yes".into());
                }
                for p in &f.pads {
                    if p.net.is_empty() || p.num.is_empty() {
                        continue;
                    }
                    let Some(sp) = pins.iter().find(|q| q.num == p.num) else { continue };
                    let name = map.get(&p.net).cloned().unwrap_or_else(|| p.net.trim_start_matches('/').to_string());
                    let lid = self.doc.new_id();
                    let lp = pos + sp.pos;
                    if let Some(sh) = self.doc.sheet_mut(sid) {
                        if !sh.labels.iter().any(|l| l.pos.near(lp, 0.01)) {
                            sh.labels.push(NetLabel::new(lid, lp, name.clone()));
                        }
                    }
                    map.entry(p.net.clone()).or_insert(name);
                }
                self.doc.components.push(c);
                x += 160.0;
                row_h = row_h.max(h * 2.0 + 40.0);
                if x > 900.0 {
                    x = 60.0;
                    y += row_h;
                    row_h = 0.0;
                }
            }
        }
        let unmatched = self.doc.components.iter().filter(|c| {
            c.pcb.is_none() && c.unit_of.is_none() && self.lib.get(&self.doc.custom_parts, &c.part).map(|p| !p.power_port && p.mount != Mount::Virtual).unwrap_or(false)
        }).count();
        let _ = fp_defs;
        if unmatched > 0 && !fps.is_empty() {
            self.report.notes.push(format!("{} schematic part(s) had no footprint on the board; they show up as \"no footprint\" in the checks.", unmatched));
        }
        map
    }

    // ------------------------------------------------------------ copper

    fn read_copper(&mut self, b: &Sx, map: &HashMap<String, String>) {
        let nets = net_table(b);
        let net_of = |n: &Sx| -> String {
            let k = match n.get("net") {
                Some(x) if x.list().len() >= 3 => x.at(2).unwrap_or("").to_string(),
                Some(x) => {
                    let a = x.at(1).unwrap_or("");
                    nets.get(a).cloned().unwrap_or_else(|| a.to_string())
                }
                None => n.s("net_name").unwrap_or("").to_string(),
            };
            if k.is_empty() {
                return k;
            }
            map.get(&k).cloned().unwrap_or_else(|| k.trim_start_matches('/').to_string())
        };
        let mut skipped_layer = 0;
        for it in b.list() {
            match it.head() {
                "segment" | "arc" => {
                    let Some(layer) = copper_layer(layer_of(it), &self.inner_map) else {
                        skipped_layer += 1;
                        continue;
                    };
                    let width = mm(it.get("width").map(|w| w.num(1)).unwrap_or(0.25));
                    let net = net_of(it);
                    let g = |k: &str| it.xya(k).map(|(x, y, _)| (x, y)).unwrap_or_default();
                    let pts = if it.head() == "arc" { arc_pts(g("start"), g("mid"), g("end")) } else { vec![g("start"), g("end")] };
                    for k in 1..pts.len() {
                        let a = self.bp(pts[k - 1].0, pts[k - 1].1);
                        let bb = self.bp(pts[k].0, pts[k].1);
                        if a.near(bb, 0.0005) {
                            continue;
                        }
                        let id = self.doc.new_id();
                        self.doc.board.tracks.push(Track { id, a, b: bb, width, layer, net: net.clone() });
                        self.report.tracks += 1;
                    }
                }
                "via" => {
                    let (x, y, _) = it.xya("at").unwrap_or_default();
                    if it.flag("blind") || it.flag("micro") || it.flag("buried") {
                        self.counts.add("blind via");
                    }
                    let id = self.doc.new_id();
                    let dia = mm(it.get("size").map(|s| s.num(1)).unwrap_or(0.6));
                    let drill = mm(it.get("drill").map(|s| s.num(1)).unwrap_or(0.3));
                    let net = net_of(it);
                    self.doc.board.vias.push(Via { id, pos: self.bp(x, y), dia, drill, net });
                    self.report.vias += 1;
                }
                "zone" => {
                    if it.get("keepout").is_some() {
                        self.counts.add("keepout");
                        continue;
                    }
                    if it.get("attr").map(|a| a.get("teardrop").is_some()).unwrap_or(false) {
                        self.counts.add("teardrop");
                        continue;
                    }
                    let net = net_of(it);
                    let mut layers: Vec<String> = vec![];
                    if let Some(l) = it.s("layer") {
                        layers.push(l.to_string());
                    }
                    if let Some(ls) = it.get("layers") {
                        for l in ls.list().iter().skip(1) {
                            if let Sx::Atom(a) = l {
                                if a == "*.Cu" || a == "F&B.Cu" {
                                    layers.push("F.Cu".into());
                                    layers.push("B.Cu".into());
                                    if a == "*.Cu" {
                                        layers.extend(self.inner_map.keys().cloned());
                                    }
                                } else {
                                    layers.push(a.clone());
                                }
                            }
                        }
                    }
                    let Some(poly) = it.get("polygon") else { continue };
                    let mut pts: Vec<Pt> = pts_of(poly).iter().map(|(x, y)| self.bp(*x, *y)).collect();
                    // KiCad clips a zone to the board edge when it fills it, so zones are often
                    // drawn larger than the board. Do the same: a zone around the whole board
                    // becomes the board shape; any other zone is trimmed to the board's extent.
                    let ol = &self.doc.board.outline;
                    if ol.len() >= 3 && pts.len() >= 3 {
                        if ol.iter().all(|p| super::geom::point_in_poly(*p, &pts)) {
                            pts = ol.clone();
                        } else {
                            let (mut lo, mut hi) = (ol[0], ol[0]);
                            for p in ol {
                                lo = pt(lo.x.min(p.x), lo.y.min(p.y));
                                hi = pt(hi.x.max(p.x), hi.y.max(p.y));
                            }
                            pts = clip_to_box(&pts, lo, hi);
                        }
                    }
                    if pts.len() < 3 {
                        continue;
                    }
                    let zname = it.s("name").map(|s| s.to_string()).unwrap_or_else(|| if net.is_empty() { "Copper".into() } else { format!("{} fill", net) });
                    for l in layers {
                        let Some(layer) = copper_layer(&l, &self.inner_map) else { continue };
                        let id = self.doc.new_id();
                        self.doc.board.pours.push(Pour { id, poly: pts.clone(), layer, net: net.clone(), name: zname.clone() });
                        self.report.zones += 1;
                    }
                }
                "gr_text" | "gr_text_box" => self.counts.add("board text"),
                "dimension" => self.counts.add("dimension"),
                "group" => {}
                h if h.starts_with("gr_") && !matches!(layer_of(it), "Edge.Cuts") => {
                    let l = layer_of(it);
                    if l.ends_with(".Cu") {
                        self.counts.add("copper drawing");
                    } else if l.contains("Silk") {
                        self.counts.add("board silk drawing");
                    }
                }
                _ => {}
            }
        }
        if skipped_layer > 0 {
            self.report.notes.push(format!("{} track segment(s) on copper layers CADCraft does not have were left out.", skipped_layer));
        }
    }

    // ------------------------------------------------------------ project rules

    fn read_rules(&mut self, pro: &Path, map: &HashMap<String, String>) {
        let Ok(text) = std::fs::read_to_string(pro) else { return };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&text) else {
            self.report.notes.push("The .kicad_pro project settings could not be read, so CADCraft's default design rules are used.".into());
            return;
        };
        let f = |v: &serde_json::Value| v.as_f64().map(|x| x as f32);
        let r = &mut self.doc.rules;
        let rules = &j["board"]["design_settings"]["rules"];
        if let Some(v) = f(&rules["min_track_width"]) {
            r.min_track = v;
        }
        if let Some(v) = f(&rules["min_through_hole_diameter"]) {
            r.min_drill = v;
        }
        if let Some(v) = f(&rules["min_via_annular_width"]) {
            r.min_annular = v;
        }
        if let Some(v) = f(&rules["min_copper_edge_clearance"]) {
            r.edge_clearance = v;
        }
        if let Some(v) = f(&rules["min_hole_to_hole"]) {
            r.hole_to_hole = v;
        }
        let classes = j["net_settings"]["classes"].as_array().cloned().unwrap_or_default();
        r.classes.clear();
        let fix_name = |n: &str| -> String { map.get(n).cloned().unwrap_or_else(|| n.trim_start_matches('/').to_string()) };
        for c in &classes {
            let name = c["name"].as_str().unwrap_or("").to_string();
            let clearance = f(&c["clearance"]);
            let width = f(&c["track_width"]);
            if name == "Default" {
                if let Some(v) = clearance {
                    r.clearance = v;
                }
                if let Some(v) = width {
                    r.track_width = v;
                }
                if let Some(v) = f(&c["via_diameter"]) {
                    r.via_dia = v;
                }
                if let Some(v) = f(&c["via_drill"]) {
                    r.via_drill = v;
                }
                continue;
            }
            let mut patterns: Vec<String> = vec![];
            for p in j["net_settings"]["netclass_patterns"].as_array().cloned().unwrap_or_default() {
                if p["netclass"].as_str() == Some(name.as_str()) {
                    if let Some(pat) = p["pattern"].as_str() {
                        // CADCraft patterns are exact names or "prefix*".
                        let cut = pat.find(['*', '?', '[']).unwrap_or(pat.len());
                        let base = fix_name(&pat[..cut]);
                        patterns.push(if cut < pat.len() { format!("{}*", base) } else { base });
                    }
                }
            }
            if let Some(obj) = j["net_settings"]["netclass_assignments"].as_object() {
                for (net, cls) in obj {
                    let hit = cls.as_str() == Some(name.as_str()) || cls.as_array().map(|a| a.iter().any(|x| x.as_str() == Some(name.as_str()))).unwrap_or(false);
                    if hit {
                        patterns.push(fix_name(net));
                    }
                }
            }
            for n in c["nets"].as_array().cloned().unwrap_or_default() {
                if let Some(n) = n.as_str() {
                    patterns.push(fix_name(n));
                }
            }
            r.classes.push(NetClass { name, patterns, track_width: width.unwrap_or(r.track_width), clearance: clearance.unwrap_or(r.clearance), target_length: 0.0, length_tolerance: 0.0 });
        }
    }

    fn finish(&mut self) {
        let info = netlist::extract(&self.doc, self.lib);
        self.report.nets = info.nets.len();
        let c = &self.counts.0;
        let mut add = |k: &str, text: &dyn Fn(usize) -> String| {
            if let Some(n) = c.get(k) {
                self.report.notes.push(text(*n));
            }
        };
        add("teardrop", &|n| format!("{} teardrop(s) were left out — CADCraft does not draw teardrops yet.", n));
        add("keepout", &|n| format!("{} keep-out area(s) were left out — CADCraft has no keep-out areas yet.", n));
        add("blind via", &|n| format!("{} blind, buried or micro via(s) were imported as ordinary through vias.", n));
        add("odd footprint angle", &|n| format!("{} footprint(s) sit at an angle that is not a multiple of 90° (for example 45°); their pads keep their exact angle, their silkscreen outline is kept as drawn.", n));
        add("bus", &|n| format!("Buses on {} sheet(s) were not drawn; the signals are still connected through their net labels.", n));
        add("bus label", &|n| format!("{} bus label(s) were left out (CADCraft has no buses yet).", n));
        add("board text", &|n| format!("{} text item(s) on the board were left out.", n));
        add("dimension", &|n| format!("{} dimension(s) were left out.", n));
        add("board silk drawing", &|n| format!("{} silkscreen drawing(s) on the board (outside footprints) were left out.", n));
        add("copper drawing", &|n| format!("{} copper drawing(s) (not tracks or zones) were left out.", n));
        add("unknown symbol", &|n| format!("{} symbol(s) whose drawing is missing from the schematic file were left out.", n));
        if self.labels_hidden_power > 0 {
            self.report.notes.push(format!("{} hidden power pin(s) were connected to their power net with a net label, as KiCad does implicitly.", self.labels_hidden_power));
        }
        // Remove sub-sheet pages that are default size anyway.
        let ids: Vec<Id> = self.doc.sheets.iter().map(|s| s.id).collect();
        self.doc.pages.retain(|k, _| ids.contains(k));
    }
}

/// `(net 3 "GND")` declarations of KiCad 6 – 9 boards: number → name.
fn net_table(b: &Sx) -> HashMap<String, String> {
    b.all("net").filter_map(|n| Some((n.at(1)?.to_string(), n.at(2)?.to_string()))).collect()
}

fn unit_letter(u: u32) -> char {
    if (1..=26).contains(&u) {
        (b'A' + (u - 1) as u8) as char
    } else {
        '?'
    }
}

fn short_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:010x}", h & 0xff_ffff_ffff)
}

fn footprint_signature(f: &FootprintDef) -> String {
    let mut s = f.name.clone();
    for p in &f.pads {
        s.push_str(&format!("|{}:{:.3},{:.3}:{:.3}x{:.3}:{:?}:{:.3}", p.num, p.pos.x, p.pos.y, p.size.x, p.size.y, p.shape, p.drill));
    }
    short_hash(&s)
}

/// Join loose outline segments into closed loops.
fn chain_loops(segs: &[Vec<(f64, f64)>]) -> Vec<Vec<(f64, f64)>> {
    let eps = 0.01;
    let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < eps && (a.1 - b.1).abs() < eps;
    let mut pieces: Vec<Vec<(f64, f64)>> = segs.iter().filter(|s| s.len() >= 2).cloned().collect();
    let mut loops = vec![];
    while let Some(mut cur) = pieces.pop() {
        loop {
            if cur.len() > 2 && close(cur[0], *cur.last().unwrap()) {
                loops.push(cur);
                break;
            }
            let end = *cur.last().unwrap();
            let start = cur[0];
            let mut joined = false;
            for i in 0..pieces.len() {
                let p = &pieces[i];
                if close(p[0], end) {
                    let p = pieces.swap_remove(i);
                    cur.extend_from_slice(&p[1..]);
                    joined = true;
                    break;
                } else if close(*p.last().unwrap(), end) {
                    let mut p = pieces.swap_remove(i);
                    p.reverse();
                    cur.extend_from_slice(&p[1..]);
                    joined = true;
                    break;
                } else if close(*p.last().unwrap(), start) {
                    let mut p = pieces.swap_remove(i);
                    p.extend_from_slice(&cur[1..]);
                    cur = p;
                    joined = true;
                    break;
                }
            }
            if !joined {
                break;
            }
        }
    }
    loops
}

/// Clips a polygon to an axis-aligned box (Sutherland–Hodgman, one box side at a time).
fn clip_to_box(poly: &[Pt], lo: Pt, hi: Pt) -> Vec<Pt> {
    let mut out = poly.to_vec();
    // (axis 0 = x / 1 = y, limit, keep values >= limit?)
    for (axis, lim, keep_above) in [(0, lo.x, true), (0, hi.x, false), (1, lo.y, true), (1, hi.y, false)] {
        let inside = |p: Pt| {
            let v = if axis == 0 { p.x } else { p.y };
            if keep_above { v >= lim } else { v <= lim }
        };
        let cross = |a: Pt, b: Pt| {
            let (va, vb) = if axis == 0 { (a.x, b.x) } else { (a.y, b.y) };
            let t = if (vb - va).abs() < 1e-9 { 0.0 } else { (lim - va) / (vb - va) };
            pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        };
        let src = std::mem::take(&mut out);
        for i in 0..src.len() {
            let (a, b) = (src[i], src[(i + 1) % src.len()]);
            match (inside(a), inside(b)) {
                (true, true) => out.push(b),
                (true, false) => out.push(cross(a, b)),
                (false, true) => {
                    out.push(cross(a, b));
                    out.push(b);
                }
                (false, false) => {}
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

fn loop_area(p: &[(f64, f64)]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (x0, y0) = p[i];
        let (x1, y1) = p[(i + 1) % p.len()];
        a += x0 * y1 - x1 * y0;
    }
    a / 2.0
}

/// KiCad projects found in the usual places, newest first (for the import screen).
pub fn find_projects() -> Vec<PathBuf> {
    let home = super::storage::home_dir();
    let mut out: Vec<(u64, PathBuf)> = vec![];
    for base in [home.join("Documents").join("KiCad"), home.join("Documents"), home.join("Desktop")] {
        let Ok(rd) = std::fs::read_dir(&base) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let Ok(inner) = std::fs::read_dir(&p) else { continue };
                for f in inner.flatten() {
                    let fp = f.path();
                    if fp.extension().map(|x| x == "kicad_pro").unwrap_or(false) && !out.iter().any(|(_, q)| q == &fp) {
                        out.push((super::storage::modified(&fp), fp));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, p)| p).take(12).collect()
}
