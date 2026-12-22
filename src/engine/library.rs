//! Built-in component library: symbols, footprints and 3D bodies are generated from
//! a few parametric builders so every part is consistent and easy to extend.

use super::geom::*;
use super::model::*;

fn pin(num: &str, name: &str, x: f32, y: f32, dir: u8, len: f32, etype: PinType) -> SymPin {
    SymPin { num: num.into(), name: name.into(), pos: pt(x, y), dir, len, etype }
}

fn two_pin(shape: SymShape, n1: &str, n2: &str, et: PinType) -> SymbolDef {
    SymbolDef {
        gfx: vec![], pin_text: 0, shape,
        half: pt(20.0, 8.0),
        pins: vec![pin("1", n1, -30.0, 0.0, 2, 10.0, et), pin("2", n2, 30.0, 0.0, 0, 10.0, et)],
    }
}

/// A rectangular IC symbol. Each side lists (number, name, type).
pub fn box_symbol(left: &[(&str, &str, PinType)], right: &[(&str, &str, PinType)], top: &[(&str, &str, PinType)], bottom: &[(&str, &str, PinType)]) -> SymbolDef {
    let rows = left.len().max(right.len()).max(1) as f32;
    let cols = top.len().max(bottom.len()) as f32;
    let hh = ((rows + 1.0) * 10.0 / 2.0 / 10.0).ceil() * 10.0;
    let hw = (((cols + 1.0) * 10.0 / 2.0 / 10.0).ceil() * 10.0).max(30.0);
    let mut pins = vec![];
    let y0 = -(rows - 1.0) * 5.0;
    let y0 = (y0 / 10.0).floor() * 10.0;
    for (i, (n, nm, t)) in left.iter().enumerate() {
        pins.push(pin(n, nm, -hw - 20.0, y0 + i as f32 * 10.0, 2, 20.0, *t));
    }
    for (i, (n, nm, t)) in right.iter().enumerate() {
        pins.push(pin(n, nm, hw + 20.0, y0 + i as f32 * 10.0, 0, 20.0, *t));
    }
    let x0 = -((top.len() as f32 - 1.0) * 5.0 / 10.0).floor() * 10.0;
    for (i, (n, nm, t)) in top.iter().enumerate() {
        pins.push(pin(n, nm, x0 + i as f32 * 10.0, -hh - 20.0, 1, 20.0, *t));
    }
    let x0 = -((bottom.len() as f32 - 1.0) * 5.0 / 10.0).floor() * 10.0;
    for (i, (n, nm, t)) in bottom.iter().enumerate() {
        pins.push(pin(n, nm, x0 + i as f32 * 10.0, hh + 20.0, 3, 20.0, *t));
    }
    let max_y = pins.iter().filter(|p| p.dir == 0 || p.dir == 2).map(|p| p.pos.y.abs()).fold(0.0, f32::max);
    let hh = hh.max(max_y + 10.0);
    SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Box, half: pt(hw, hh), pins }
}

/// Generic numbered box symbol (pins split left/right) used by the part creator.
pub fn auto_box_symbol(names: &[String]) -> SymbolDef {
    let n = names.len();
    let half = (n + 1) / 2;
    let mk = |i: usize| -> (String, String) { ((i + 1).to_string(), names[i].clone()) };
    let left: Vec<(String, String)> = (0..half).map(mk).collect();
    let right: Vec<(String, String)> = (half..n).rev().map(mk).collect();
    let typ = |nm: &str| -> PinType {
        let u = nm.to_uppercase();
        if u.contains("GND") || u.contains("VSS") {
            PinType::PowerIn
        } else if u.contains("VCC") || u.contains("VDD") || u.starts_with('+') || u == "VIN" {
            PinType::PowerIn
        } else if u == "NC" {
            PinType::NoConnect
        } else {
            PinType::Bidir
        }
    };
    let l: Vec<(&str, &str, PinType)> = left.iter().map(|(a, b)| (a.as_str(), b.as_str(), typ(b))).collect();
    let r: Vec<(&str, &str, PinType)> = right.iter().map(|(a, b)| (a.as_str(), b.as_str(), typ(b))).collect();
    box_symbol(&l, &r, &[], &[])
}

// ---------------------------------------------------------------- footprints

fn silk_rect(hw: f32, hh: f32) -> Vec<(Pt, Pt)> {
    let c = [pt(-hw, -hh), pt(hw, -hh), pt(hw, hh), pt(-hw, hh)];
    (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect()
}

pub fn fp_chip(name: &str, x: f32, sw: f32, sh: f32, body: Pt) -> FootprintDef {
    FootprintDef {
        name: name.into(),
        pads: vec![
            PadDef { angle: 0.0, back: false, corner: 0.0, num: "1".into(), pos: pt(-x, 0.0), size: pt(sw, sh), shape: PadShape::Rect, drill: 0.0 },
            PadDef { angle: 0.0, back: false, corner: 0.0, num: "2".into(), pos: pt(x, 0.0), size: pt(sw, sh), shape: PadShape::Rect, drill: 0.0 },
        ],
        court: pt(x + sw / 2.0 + 0.25, (sh / 2.0).max(body.y) + 0.25),
        silk: vec![(pt(-body.x * 0.3, -body.y - 0.15), pt(body.x * 0.3, -body.y - 0.15)), (pt(-body.x * 0.3, body.y + 0.15), pt(body.x * 0.3, body.y + 0.15))],
    }
}

pub fn fp_two_tht(name: &str, pitch: f32, pad: f32, drill: f32, body: Pt) -> FootprintDef {
    FootprintDef {
        name: name.into(),
        pads: vec![
            PadDef { angle: 0.0, back: false, corner: 0.0, num: "1".into(), pos: pt(-pitch / 2.0, 0.0), size: pt(pad, pad), shape: PadShape::Rect, drill },
            PadDef { angle: 0.0, back: false, corner: 0.0, num: "2".into(), pos: pt(pitch / 2.0, 0.0), size: pt(pad, pad), shape: PadShape::Round, drill },
        ],
        court: pt(body.x + 0.25, body.y + 0.25),
        silk: silk_rect(body.x, body.y),
    }
}

pub fn fp_header(n: usize, pitch: f32) -> FootprintDef {
    let y0 = -(n as f32 - 1.0) * pitch / 2.0;
    FootprintDef {
        name: format!("Header 1x{:02} {:.2}mm", n, pitch),
        pads: (0..n)
            .map(|i| PadDef { angle: 0.0, back: false, corner: 0.0, num: (i + 1).to_string(), pos: pt(0.0, y0 + i as f32 * pitch), size: pt(1.7, 1.7), shape: if i == 0 { PadShape::Rect } else { PadShape::Round }, drill: 1.0 })
            .collect(),
        court: pt(1.52, n as f32 * pitch / 2.0 + 0.25),
        silk: silk_rect(1.27, n as f32 * pitch / 2.0),
    }
}

pub fn fp_dual_row(name: &str, n: usize, pitch: f32, row: f32, pad: Pt, drill: f32, body: Pt) -> FootprintDef {
    let per = n / 2;
    let y0 = -(per as f32 - 1.0) * pitch / 2.0;
    let mut pads = vec![];
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (i + 1).to_string(), pos: pt(-row, y0 + i as f32 * pitch), size: pad, shape: if drill > 0.0 { if i == 0 { PadShape::Rect } else { PadShape::Round } } else { PadShape::Rect }, drill });
    }
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (per + i + 1).to_string(), pos: pt(row, y0 + (per - 1 - i) as f32 * pitch), size: pad, shape: if drill > 0.0 { PadShape::Round } else { PadShape::Rect }, drill });
    }
    let mut silk = silk_rect(body.x, body.y);
    silk.push((pt(-body.x, y0 - 0.9), pt(-body.x + 0.6, y0 - 0.9)));
    FootprintDef { name: name.into(), pads, court: pt(row + pad.x / 2.0 + 0.25, body.y.max(per as f32 * pitch / 2.0) + 0.25), silk }
}

pub fn fp_quad(name: &str, n: usize, pitch: f32, row: f32, pad: Pt, body: f32) -> FootprintDef {
    let per = n / 4;
    let o = -(per as f32 - 1.0) * pitch / 2.0;
    let mut pads = vec![];
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (i + 1).to_string(), pos: pt(-row, o + i as f32 * pitch), size: pad, shape: PadShape::Rect, drill: 0.0 });
    }
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (per + i + 1).to_string(), pos: pt(o + i as f32 * pitch, row), size: pt(pad.y, pad.x), shape: PadShape::Rect, drill: 0.0 });
    }
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (2 * per + i + 1).to_string(), pos: pt(row, -o - i as f32 * pitch), size: pad, shape: PadShape::Rect, drill: 0.0 });
    }
    for i in 0..per {
        pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: (3 * per + i + 1).to_string(), pos: pt(-o - i as f32 * pitch, -row), size: pt(pad.y, pad.x), shape: PadShape::Rect, drill: 0.0 });
    }
    let mut silk = silk_rect(body, body);
    silk.push((pt(-body - 0.6, o - 0.6), pt(-body, o - 0.6)));
    FootprintDef { name: name.into(), pads, court: pt(row + pad.x / 2.0 + 0.25, row + pad.x / 2.0 + 0.25), silk }
}

pub fn fp_sot23(n: usize) -> FootprintDef {
    let p = |num: &str, x: f32, y: f32| PadDef { angle: 0.0, back: false, corner: 0.0, num: num.into(), pos: pt(x, y), size: pt(0.6, 1.0), shape: PadShape::Rect, drill: 0.0 };
    let pads = if n == 3 {
        vec![p("1", -0.95, 1.1), p("2", 0.95, 1.1), p("3", 0.0, -1.1)]
    } else {
        vec![p("1", -0.95, 1.1), p("2", 0.0, 1.1), p("3", 0.95, 1.1), p("4", 0.95, -1.1), p("5", -0.95, -1.1)]
    };
    FootprintDef { name: if n == 3 { "SOT-23".into() } else { "SOT-23-5".into() }, pads, court: pt(1.7, 1.9), silk: vec![(pt(-1.5, -0.4), pt(-1.5, 0.4)), (pt(1.5, -0.4), pt(1.5, 0.4))] }
}

pub fn fp_sot223() -> FootprintDef {
    let mut pads: Vec<PadDef> = (0..3).map(|i| PadDef { angle: 0.0, back: false, corner: 0.0, num: (i + 1).to_string(), pos: pt(-2.3 + i as f32 * 2.3, 3.15), size: pt(1.0, 2.0), shape: PadShape::Rect, drill: 0.0 }).collect();
    pads.push(PadDef { angle: 0.0, back: false, corner: 0.0, num: "4".into(), pos: pt(0.0, -3.15), size: pt(3.3, 2.0), shape: PadShape::Rect, drill: 0.0 });
    FootprintDef { name: "SOT-223".into(), pads, court: pt(3.6, 4.4), silk: silk_rect(3.3, 1.8) }
}

pub fn fp_tact() -> FootprintDef {
    let p = |num: &str, x: f32, y: f32| PadDef { angle: 0.0, back: false, corner: 0.0, num: num.into(), pos: pt(x, y), size: pt(1.8, 1.8), shape: PadShape::Round, drill: 1.0 };
    FootprintDef { name: "Switch 6x6 THT".into(), pads: vec![p("1", -3.25, -2.25), p("2", 3.25, -2.25), p("1", -3.25, 2.25), p("2", 3.25, 2.25)], court: pt(4.4, 3.5), silk: silk_rect(3.0, 3.0) }
}

/// All footprints offered in the footprint picker.
pub fn footprint_catalog() -> Vec<FootprintDef> {
    vec![
        fp_chip("0603", 0.8, 0.8, 0.95, pt(0.8, 0.4)),
        fp_chip("0805", 0.95, 1.0, 1.25, pt(1.0, 0.62)),
        fp_chip("1206", 1.5, 1.2, 1.7, pt(1.6, 0.8)),
        fp_chip("1210", 1.45, 1.3, 2.6, pt(1.6, 1.25)),
        fp_chip("SOD-123", 1.6, 0.9, 1.2, pt(1.4, 0.8)),
        fp_chip("SMA", 2.0, 1.5, 1.7, pt(2.2, 1.3)),
        fp_two_tht("Axial 10.16mm", 10.16, 1.6, 0.8, pt(3.2, 1.2)),
        fp_two_tht("Radial 5mm", 2.0, 1.6, 0.8, pt(2.5, 2.5)),
        fp_two_tht("LED 3mm", 2.54, 1.7, 0.9, pt(1.9, 1.9)),
        fp_two_tht("HC49 crystal", 4.88, 1.5, 0.8, pt(5.6, 2.3)),
        fp_two_tht("JST PH 2-pin", 2.0, 1.4, 0.75, pt(2.9, 2.4)),
        fp_header(2, 2.54),
        fp_header(3, 2.54),
        fp_header(4, 2.54),
        fp_header(6, 2.54),
        fp_header(8, 2.54),
        fp_sot23(3),
        fp_sot23(5),
        fp_sot223(),
        fp_dual_row("SOIC-8", 8, 1.27, 2.7, pt(1.55, 0.6), 0.0, pt(1.95, 2.45)),
        fp_dual_row("DIP-8", 8, 2.54, 3.81, pt(1.6, 1.6), 0.8, pt(3.2, 4.9)),
        fp_dual_row("DIP-14", 14, 2.54, 3.81, pt(1.6, 1.6), 0.8, pt(3.2, 8.7)),
        fp_dual_row("SOIC-14", 14, 1.27, 2.7, pt(1.55, 0.6), 0.0, pt(1.95, 4.35)),
        fp_quad("TQFP-32", 32, 0.8, 4.25, pt(1.5, 0.5), 3.5),
        fp_tact(),
    ]
}

pub fn find_footprint(name: &str) -> Option<FootprintDef> {
    footprint_catalog().into_iter().find(|f| f.name == name)
}

// ---------------------------------------------------------------- parts

struct P<'a> {
    id: &'a str,
    name: &'a str,
    cat: &'a str,
    desc: &'a str,
    prefix: &'a str,
    value: &'a str,
    mfr: &'a str,
    mpn: &'a str,
    price: f32,
    stock: u32,
    specs: &'a [(&'a str, &'a str)],
}

fn part(p: P, symbol: SymbolDef, fp: Option<FootprintDef>, model: Option<Model3d>) -> PartDef {
    let mount = match &fp {
        None => Mount::Virtual,
        Some(f) => {
            if f.pads.iter().any(|p| p.drill > 0.0) {
                Mount::Tht
            } else {
                Mount::Smd
            }
        }
    };
    let sku: u32 = p.id.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 900000 + 100000;
    PartDef {
        id: p.id.into(),
        name: p.name.into(),
        category: p.cat.into(),
        description: p.desc.into(),
        prefix: p.prefix.into(),
        value: p.value.into(),
        package: fp.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| "—".into()),
        mount,
        manufacturer: p.mfr.into(),
        mpn: p.mpn.into(),
        supplier: if fp.is_some() { "Sample catalogue".into() } else { String::new() },
        supplier_pn: if fp.is_some() { format!("SC-{}", sku) } else { String::new() },
        datasheet: if p.mpn.is_empty() { String::new() } else { format!("Datasheet for {} (link not set)", p.mpn) },
        price: p.price,
        stock: p.stock,
        specs: p.specs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        symbol,
        footprint: fp,
        model,
        power_port: false,
        custom: false,
    }
}

fn m(kind: BodyKind, w: f32, l: f32, h: f32, c: [u8; 3]) -> Option<Model3d> {
    Some(Model3d { kind, size: [w, l, h], color: c })
}

use PinType::*;

pub fn builtin_parts() -> Vec<PartDef> {
    let mut v = vec![];
    let res = two_pin(SymShape::Resistor, "1", "2", Passive);
    v.push(part(P { id: "res-0805", name: "Resistor 0805", cat: "Passives", desc: "Thick-film chip resistor, 1/8 W, general purpose.", prefix: "R", value: "10k", mfr: "Yageo", mpn: "RC0805FR-0710KL", price: 0.01, stock: 482000, specs: &[("Resistance", "10 kΩ"), ("Tolerance", "±1%"), ("Power", "0.125 W"), ("Voltage", "150 V")] }, res.clone(), Some(fp_chip("0805", 0.95, 1.0, 1.25, pt(1.0, 0.62))), m(BodyKind::Chip, 1.25, 2.0, 0.5, [30, 30, 32])));
    v.push(part(P { id: "res-0603", name: "Resistor 0603", cat: "Passives", desc: "Compact thick-film chip resistor, 1/10 W.", prefix: "R", value: "1k", mfr: "Yageo", mpn: "RC0603FR-071KL", price: 0.01, stock: 910000, specs: &[("Resistance", "1 kΩ"), ("Tolerance", "±1%"), ("Power", "0.1 W"), ("Voltage", "75 V")] }, res.clone(), Some(fp_chip("0603", 0.8, 0.8, 0.95, pt(0.8, 0.4))), m(BodyKind::Chip, 0.8, 1.6, 0.45, [30, 30, 32])));
    v.push(part(P { id: "res-axial", name: "Resistor through-hole", cat: "Passives", desc: "Axial carbon-film resistor, 1/4 W. Easy to hand-solder.", prefix: "R", value: "330", mfr: "Generic", mpn: "CF14JT330R", price: 0.02, stock: 120000, specs: &[("Resistance", "330 Ω"), ("Tolerance", "±5%"), ("Power", "0.25 W"), ("Voltage", "250 V")] }, res, Some(fp_two_tht("Axial 10.16mm", 10.16, 1.6, 0.8, pt(3.2, 1.2))), m(BodyKind::Cylinder, 2.4, 6.3, 2.4, [214, 190, 150])));
    let cap = two_pin(SymShape::Capacitor, "1", "2", Passive);
    v.push(part(P { id: "cap-0805", name: "Capacitor 0805", cat: "Passives", desc: "Multilayer ceramic capacitor (MLCC), X7R. Typical decoupling part.", prefix: "C", value: "100nF", mfr: "Samsung", mpn: "CL21B104KBCNNNC", price: 0.01, stock: 630000, specs: &[("Capacitance", "100 nF"), ("Voltage", "50 V"), ("Dielectric", "X7R"), ("Tolerance", "±10%")] }, cap.clone(), Some(fp_chip("0805", 0.95, 1.0, 1.25, pt(1.0, 0.62))), m(BodyKind::Chip, 1.25, 2.0, 0.8, [176, 140, 96])));
    v.push(part(P { id: "cap-0603", name: "Capacitor 0603", cat: "Passives", desc: "Small MLCC, X5R. Good bulk decoupling near chips.", prefix: "C", value: "1uF", mfr: "Samsung", mpn: "CL10A105KO8NNNC", price: 0.01, stock: 840000, specs: &[("Capacitance", "1 µF"), ("Voltage", "16 V"), ("Dielectric", "X5R"), ("Tolerance", "±10%")] }, cap, Some(fp_chip("0603", 0.8, 0.8, 0.95, pt(0.8, 0.4))), m(BodyKind::Chip, 0.8, 1.6, 0.8, [176, 140, 96])));
    v.push(part(P { id: "cap-elec", name: "Electrolytic capacitor", cat: "Passives", desc: "Aluminium electrolytic, radial. Polarised: the + pin must go to the higher voltage.", prefix: "C", value: "100uF", mfr: "Nichicon", mpn: "UVR1E101MED", price: 0.08, stock: 54000, specs: &[("Capacitance", "100 µF"), ("Voltage", "25 V"), ("Polarised", "Yes")] }, two_pin(SymShape::PolarCap, "+", "-", Passive), Some(fp_two_tht("Radial 5mm", 2.0, 1.6, 0.8, pt(2.5, 2.5))), m(BodyKind::Cylinder, 5.0, 5.0, 11.0, [40, 60, 140])));
    v.push(part(P { id: "ind-1210", name: "Inductor 1210", cat: "Passives", desc: "Shielded power inductor for regulators and filters.", prefix: "L", value: "10uH", mfr: "Murata", mpn: "LQH32CN100K23", price: 0.12, stock: 22000, specs: &[("Inductance", "10 µH"), ("Current", "300 mA")] }, two_pin(SymShape::Inductor, "1", "2", Passive), Some(fp_chip("1210", 1.45, 1.3, 2.6, pt(1.6, 1.25))), m(BodyKind::Block, 2.5, 3.2, 2.0, [60, 60, 64])));
    v.push(part(P { id: "fuse-1206", name: "Fuse 1206", cat: "Passives", desc: "Fast-blow chip fuse. Protects the circuit from overcurrent.", prefix: "F", value: "500mA", mfr: "Littelfuse", mpn: "0466.500NR", price: 0.15, stock: 18000, specs: &[("Current", "500 mA"), ("Voltage", "63 V")] }, two_pin(SymShape::Fuse, "1", "2", Passive), Some(fp_chip("1206", 1.5, 1.2, 1.7, pt(1.6, 0.8))), m(BodyKind::Chip, 1.6, 3.2, 0.6, [230, 230, 220])));
    let led = || SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Led, half: pt(20.0, 8.0), pins: vec![pin("2", "A", -30.0, 0.0, 2, 10.0, Passive), pin("1", "K", 30.0, 0.0, 0, 10.0, Passive)] };
    v.push(part(P { id: "led-0805", name: "LED 0805 red", cat: "Optoelectronics", desc: "Red indicator LED. Needs a series resistor to limit current.", prefix: "D", value: "Red", mfr: "Kingbright", mpn: "APT2012EC", price: 0.03, stock: 210000, specs: &[("Colour", "Red"), ("Forward voltage", "2.0 V"), ("Current", "20 mA")] }, led(), Some(fp_chip("0805", 0.95, 1.0, 1.25, pt(1.0, 0.62))), m(BodyKind::Led, 1.25, 2.0, 0.8, [230, 40, 40])));
    v.push(part(P { id: "led-3mm", name: "LED 3 mm green", cat: "Optoelectronics", desc: "Through-hole green LED, the classic beginner part. Long leg is the anode (+).", prefix: "D", value: "Green", mfr: "Generic", mpn: "LTL-4231N", price: 0.05, stock: 60000, specs: &[("Colour", "Green"), ("Forward voltage", "2.1 V"), ("Current", "20 mA")] }, led(), Some(fp_two_tht("LED 3mm", 2.54, 1.7, 0.9, pt(1.9, 1.9))), m(BodyKind::Led, 3.0, 3.0, 5.3, [60, 220, 90])));
    let diode = || SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Diode, half: pt(20.0, 8.0), pins: vec![pin("2", "A", -30.0, 0.0, 2, 10.0, Passive), pin("1", "K", 30.0, 0.0, 0, 10.0, Passive)] };
    v.push(part(P { id: "diode-1n4148", name: "Signal diode 1N4148W", cat: "Discretes", desc: "Fast small-signal switching diode.", prefix: "D", value: "1N4148W", mfr: "Diodes Inc.", mpn: "1N4148W-7-F", price: 0.02, stock: 330000, specs: &[("Reverse voltage", "75 V"), ("Current", "300 mA")] }, diode(), Some(fp_chip("SOD-123", 1.6, 0.9, 1.2, pt(1.4, 0.8))), m(BodyKind::Block, 1.6, 2.7, 1.1, [30, 30, 32])));
    v.push(part(P { id: "diode-ss14", name: "Schottky diode SS14", cat: "Discretes", desc: "1 A Schottky rectifier. Low voltage drop; common for reverse-polarity protection.", prefix: "D", value: "SS14", mfr: "onsemi", mpn: "SS14", price: 0.04, stock: 150000, specs: &[("Reverse voltage", "40 V"), ("Current", "1 A"), ("Forward voltage", "0.5 V")] }, diode(), Some(fp_chip("SMA", 2.0, 1.5, 1.7, pt(2.2, 1.3))), m(BodyKind::Block, 2.6, 4.3, 2.1, [30, 30, 32])));
    v.push(part(P { id: "npn-3904", name: "NPN transistor MMBT3904", cat: "Discretes", desc: "General purpose NPN transistor for switching small loads.", prefix: "Q", value: "MMBT3904", mfr: "onsemi", mpn: "MMBT3904LT1G", price: 0.02, stock: 270000, specs: &[("Vce max", "40 V"), ("Ic max", "200 mA"), ("hFE", "100-300")] }, SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Npn, half: pt(15.0, 20.0), pins: vec![pin("1", "B", -30.0, 0.0, 2, 15.0, Input), pin("3", "C", 10.0, -30.0, 1, 12.0, Passive), pin("2", "E", 10.0, 30.0, 3, 12.0, Passive)] }, Some(fp_sot23(3)), m(BodyKind::Block, 1.3, 2.9, 1.0, [30, 30, 32])));
    v.push(part(P { id: "nmos-ao3400", name: "N-channel MOSFET AO3400", cat: "Discretes", desc: "Logic-level MOSFET. Switches up to several amps from a microcontroller pin.", prefix: "Q", value: "AO3400A", mfr: "Alpha & Omega", mpn: "AO3400A", price: 0.05, stock: 190000, specs: &[("Vds max", "30 V"), ("Id max", "5.7 A"), ("Rds(on)", "28 mΩ")] }, SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Nmos, half: pt(15.0, 20.0), pins: vec![pin("1", "G", -30.0, 0.0, 2, 15.0, Input), pin("3", "D", 10.0, -30.0, 1, 12.0, Passive), pin("2", "S", 10.0, 30.0, 3, 12.0, Passive)] }, Some(fp_sot23(3)), m(BodyKind::Block, 1.3, 2.9, 1.0, [30, 30, 32])));
    v.push(part(P { id: "opamp-mcp6001", name: "Op-amp MCP6001", cat: "Integrated circuits", desc: "Single rail-to-rail op-amp, 1.8-6 V supply.", prefix: "U", value: "MCP6001", mfr: "Microchip", mpn: "MCP6001T-I/OT", price: 0.25, stock: 41000, specs: &[("Supply", "1.8-6 V"), ("GBW", "1 MHz"), ("Channels", "1")] }, SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Opamp, half: pt(30.0, 30.0), pins: vec![pin("4", "-", -40.0, -10.0, 2, 10.0, Input), pin("3", "+", -40.0, 10.0, 2, 10.0, Input), pin("1", "OUT", 40.0, 0.0, 0, 10.0, Output), pin("5", "V+", 0.0, -30.0, 1, 15.0, PowerIn), pin("2", "V-", 0.0, 30.0, 3, 15.0, PowerIn)] }, Some(fp_sot23(5)), m(BodyKind::Block, 1.6, 2.9, 1.1, [30, 30, 32])));
    v.push(part(P { id: "ne555-dip", name: "Timer NE555 (DIP-8)", cat: "Integrated circuits", desc: "The classic 555 timer: blinkers, tone generators, delays.", prefix: "U", value: "NE555P", mfr: "Texas Instruments", mpn: "NE555P", price: 0.30, stock: 35000, specs: &[("Supply", "4.5-16 V"), ("Frequency", "up to 100 kHz")] }, box_symbol(&[("2", "TRIG", Input), ("6", "THR", Input), ("5", "CV", Input), ("4", "RESET", Input)], &[("3", "OUT", Output), ("7", "DIS", Output)], &[("8", "VCC", PowerIn)], &[("1", "GND", PowerIn)]), Some(fp_dual_row("DIP-8", 8, 2.54, 3.81, pt(1.6, 1.6), 0.8, pt(3.2, 4.9))), m(BodyKind::Block, 6.4, 9.6, 3.3, [28, 28, 30])));
    v.push(part(P { id: "ne555-soic", name: "Timer NE555 (SOIC-8)", cat: "Integrated circuits", desc: "Surface-mount 555 timer.", prefix: "U", value: "NE555D", mfr: "Texas Instruments", mpn: "NE555DR", price: 0.25, stock: 52000, specs: &[("Supply", "4.5-16 V"), ("Frequency", "up to 100 kHz")] }, box_symbol(&[("2", "TRIG", Input), ("6", "THR", Input), ("5", "CV", Input), ("4", "RESET", Input)], &[("3", "OUT", Output), ("7", "DIS", Output)], &[("8", "VCC", PowerIn)], &[("1", "GND", PowerIn)]), Some(fp_dual_row("SOIC-8", 8, 1.27, 2.7, pt(1.55, 0.6), 0.0, pt(1.95, 2.45))), m(BodyKind::Block, 3.9, 4.9, 1.5, [28, 28, 30])));
    v.push(part(P { id: "ams1117-33", name: "3.3 V regulator AMS1117", cat: "Power", desc: "Linear regulator, 1 A. Turns 5 V into 3.3 V. Needs capacitors on input and output.", prefix: "U", value: "AMS1117-3.3", mfr: "Advanced Monolithic", mpn: "AMS1117-3.3", price: 0.10, stock: 400000, specs: &[("Output", "3.3 V"), ("Current", "1 A"), ("Dropout", "1.1 V"), ("Input max", "15 V")] }, box_symbol(&[("3", "VIN", PowerIn)], &[("2", "VOUT", PowerOut), ("4", "TAB", PowerOut)], &[], &[("1", "GND", PowerIn)]), Some(fp_sot223()), m(BodyKind::Block, 3.5, 6.5, 1.6, [28, 28, 30])));
    let atm = [
        "PD3", "PD4", "GND", "VCC", "GND", "VCC", "XTAL1", "XTAL2", "PD5", "PD6", "PD7", "PB0", "PB1", "PB2", "PB3", "PB4", "PB5", "AVCC", "ADC6", "AREF", "GND", "ADC7", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "RESET", "PD0", "PD1", "PD2",
    ];
    let names: Vec<String> = atm.iter().map(|s| s.to_string()).collect();
    v.push(part(P { id: "atmega328p", name: "Microcontroller ATmega328P", cat: "Integrated circuits", desc: "8-bit AVR microcontroller, 32 KB flash. The chip inside many hobby boards.", prefix: "U", value: "ATmega328P-AU", mfr: "Microchip", mpn: "ATMEGA328P-AU", price: 2.10, stock: 8200, specs: &[("Core", "AVR 8-bit"), ("Flash", "32 KB"), ("Supply", "1.8-5.5 V"), ("Max clock", "20 MHz")] }, auto_box_symbol(&names), Some(fp_quad("TQFP-32", 32, 0.8, 4.25, pt(1.5, 0.5), 3.5)), m(BodyKind::Block, 7.0, 7.0, 1.2, [28, 28, 30])));
    for n in [2usize, 3, 4, 6] {
        let pins: Vec<(String, String)> = (1..=n).map(|i| (i.to_string(), format!("{}", i))).collect();
        let l: Vec<(&str, &str, PinType)> = pins.iter().map(|(a, b)| (a.as_str(), b.as_str(), Passive)).collect();
        let mut sym = box_symbol(&[], &l, &[], &[]);
        sym.half.x = 10.0;
        for p in sym.pins.iter_mut() {
            p.pos.x = 30.0;
        }
        v.push(part(P { id: Box::leak(format!("header-1x{}", n).into_boxed_str()), name: Box::leak(format!("Pin header 1x{}", n).into_boxed_str()), cat: "Connectors", desc: "Straight 2.54 mm pin header. Connect wires, power or programmers.", prefix: "J", value: Box::leak(format!("Conn_1x{:02}", n).into_boxed_str()), mfr: "Generic", mpn: Box::leak(format!("PH-1x{:02}-254", n).into_boxed_str()), price: 0.04, stock: 99000, specs: &[("Pitch", "2.54 mm"), ("Rows", "1")] }, sym, Some(fp_header(n, 2.54)), m(BodyKind::Header, 2.54, 2.54 * n as f32, 8.5, [24, 24, 26])));
    }
    v.push(part(P { id: "jst-ph2", name: "Battery connector JST-PH", cat: "Connectors", desc: "2-pin 2.0 mm connector, the usual plug on small lithium batteries.", prefix: "J", value: "BAT", mfr: "JST", mpn: "S2B-PH-K-S", price: 0.08, stock: 47000, specs: &[("Pitch", "2.0 mm"), ("Current", "2 A")] }, two_pin(SymShape::Battery, "+", "-", PowerOut), Some(fp_two_tht("JST PH 2-pin", 2.0, 1.4, 0.75, pt(2.9, 2.4))), m(BodyKind::Block, 6.0, 4.5, 6.0, [235, 235, 225])));
    v.push(part(P { id: "tact-6x6", name: "Push button 6x6", cat: "Electromechanical", desc: "Momentary tactile switch. Pins 1-1 and 2-2 are joined inside.", prefix: "SW", value: "Button", mfr: "C&K", mpn: "PTS645SM43", price: 0.06, stock: 73000, specs: &[("Travel", "0.25 mm"), ("Rating", "50 mA 12 V")] }, two_pin(SymShape::Button, "1", "2", Passive), Some(fp_tact()), m(BodyKind::Block, 6.0, 6.0, 4.3, [40, 40, 44])));
    v.push(part(P { id: "xtal-16m", name: "Crystal 16 MHz", cat: "Frequency control", desc: "Quartz crystal for microcontroller clocks. Needs two small load capacitors.", prefix: "Y", value: "16MHz", mfr: "Abracon", mpn: "ABL-16.000MHZ-B2", price: 0.18, stock: 26000, specs: &[("Frequency", "16 MHz"), ("Load", "18 pF")] }, two_pin(SymShape::Crystal, "1", "2", Passive), Some(fp_two_tht("HC49 crystal", 4.88, 1.5, 0.8, pt(5.6, 2.3))), m(BodyKind::Block, 4.6, 11.0, 3.5, [200, 200, 205])));
    // Power symbols
    let gnd = SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Ground, half: pt(10.0, 10.0), pins: vec![pin("1", "GND", 0.0, 0.0, 1, 0.0, PowerOut)] };
    let mut g = part(P { id: "pwr-gnd", name: "Ground", cat: "Power symbols", desc: "Connects to the global ground net. Every circuit needs a ground reference.", prefix: "#PWR", value: "GND", mfr: "", mpn: "", price: 0.0, stock: 0, specs: &[] }, gnd, None, None);
    g.power_port = true;
    v.push(g);
    for (id, val) in [("pwr-vcc", "VCC"), ("pwr-5v", "+5V"), ("pwr-3v3", "+3V3"), ("pwr-12v", "+12V")] {
        let sym = SymbolDef { gfx: vec![], pin_text: 0, shape: SymShape::Supply, half: pt(10.0, 10.0), pins: vec![pin("1", val, 0.0, 0.0, 3, 0.0, PowerOut)] };
        let mut s = part(P { id, name: Box::leak(format!("Supply {}", val).into_boxed_str()), cat: "Power symbols", desc: "Connects to a named global supply net. All symbols with the same name are joined.", prefix: "#PWR", value: val, mfr: "", mpn: "", price: 0.0, stock: 0, specs: &[] }, sym, None, None);
        s.power_port = true;
        v.push(s);
    }
    v
}

pub struct Library {
    pub parts: Vec<PartDef>,
}

impl Library {
    pub fn new() -> Library {
        Library { parts: builtin_parts() }
    }
    pub fn with_custom<'a>(&'a self, custom: &'a [PartDef]) -> Vec<&'a PartDef> {
        self.parts.iter().chain(custom.iter()).collect()
    }
    pub fn get<'a>(&'a self, custom: &'a [PartDef], id: &str) -> Option<&'a PartDef> {
        custom.iter().find(|p| p.id == id).or_else(|| self.parts.iter().find(|p| p.id == id))
    }
    pub fn categories(&self) -> Vec<String> {
        let mut c: Vec<String> = vec![];
        for p in &self.parts {
            if !c.contains(&p.category) {
                c.push(p.category.clone());
            }
        }
        c
    }
}

/// Fuzzy-ish search: every word of the query must appear in name, value, MPN,
/// description, package or a spec.
pub fn part_matches(p: &PartDef, q: &str) -> bool {
    let hay = format!(
        "{} {} {} {} {} {} {} {}",
        p.name,
        p.value,
        p.mpn,
        p.description,
        p.package,
        p.category,
        p.manufacturer,
        p.specs.iter().map(|(a, b)| format!("{} {}", a, b)).collect::<Vec<_>>().join(" ")
    )
    .to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

/// Footprint a component actually uses (override or the part default).
pub fn footprint_for(part: &PartDef, override_name: &str) -> Option<FootprintDef> {
    if !override_name.is_empty() {
        if let Some(f) = find_footprint(override_name) {
            return Some(f);
        }
    }
    part.footprint.clone()
}
