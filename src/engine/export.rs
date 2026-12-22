//! Manufacturing outputs. Every copper/mask/silk layer is first turned into a list of
//! primitives; the Gerber writer and the on-screen manufacturing preview both read that
//! same list, so what you preview is exactly what is exported.

use super::geom::*;
use super::library::*;
use super::model::*;
use super::netlist::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub enum PrimKind {
    Line { a: Pt, b: Pt, w: f32 },
    Flash { pos: Pt, size: Pt, shape: PadShape },
    Region(Vec<Pt>),
}

#[derive(Clone, Debug)]
pub struct Prim {
    pub dark: bool,
    pub kind: PrimKind,
}

/// A pad as a flash, or as an outline region when it is rotated off the grid.
fn pad_prim(p: &PadInst, grow: f32, dark: bool) -> Prim {
    if p.rotated() || p.corner > 0.0 {
        Prim { dark, kind: PrimKind::Region(p.outline(grow)) }
    } else {
        Prim { dark, kind: PrimKind::Flash { pos: p.pos, size: p.size + pt(2.0 * grow, 2.0 * grow), shape: p.shape } }
    }
}

fn line(a: Pt, b: Pt, w: f32) -> Prim {
    Prim { dark: true, kind: PrimKind::Line { a, b, w } }
}

pub fn layer_prims(doc: &Document, lib: &Library, cu: &Copper, layer: Layer) -> Vec<Prim> {
    let b = &doc.board;
    let r = &doc.rules;
    let mut out = vec![];
    match layer {
        l if l.is_copper() => {
            // Pours first, then clearances cut out of them, then all copper on top.
            for po in b.pours.iter().filter(|p| p.layer == l) {
                out.push(Prim { dark: true, kind: PrimKind::Region(po.poly.clone()) });
                for p in cu.pads.iter().filter(|p| p.on(l) && p.net != po.net) {
                    let c = r.clearance_for(&p.net, &po.net);
                    out.push(pad_prim(p, c, false));
                }
                for t in b.tracks.iter().filter(|t| t.layer == l && t.net != po.net) {
                    let c = r.clearance_for(&t.net, &po.net);
                    out.push(Prim { dark: false, kind: PrimKind::Line { a: t.a, b: t.b, w: t.width + 2.0 * c } });
                }
                for v in b.vias.iter().filter(|v| v.net != po.net) {
                    let c = r.clearance_for(&v.net, &po.net);
                    out.push(Prim { dark: false, kind: PrimKind::Flash { pos: v.pos, size: pt(v.dia + 2.0 * c, v.dia + 2.0 * c), shape: PadShape::Round } });
                }
            }
            for t in b.tracks.iter().filter(|t| t.layer == l) {
                out.push(line(t.a, t.b, t.width));
            }
            for p in cu.pads.iter().filter(|p| p.on(l)) {
                out.push(pad_prim(p, 0.0, true));
            }
            for v in &b.vias {
                out.push(Prim { dark: true, kind: PrimKind::Flash { pos: v.pos, size: pt(v.dia, v.dia), shape: PadShape::Round } });
            }
        }
        Layer::TopMask | Layer::BotMask => {
            let want = if layer == Layer::TopMask { Layer::TopCu } else { Layer::BotCu };
            let e = r.mask_expansion;
            for p in cu.pads.iter().filter(|p| p.on(want)) {
                out.push(pad_prim(p, e, true));
            }
        }
        Layer::TopPaste | Layer::BotPaste => {
            let side = if layer == Layer::TopPaste { PadSide::Top } else { PadSide::Bottom };
            for p in cu.pads.iter().filter(|p| p.side == side) {
                out.push(pad_prim(p, 0.0, true));
            }
        }
        Layer::TopSilk | Layer::BotSilk => {
            let bottom = layer == Layer::BotSilk;
            for c in &doc.components {
                let Some(pl) = &c.pcb else { continue };
                if pl.bottom != bottom {
                    continue;
                }
                let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
                let Some(fp) = footprint_for(part, &c.footprint) else { continue };
                for (a, bb) in &fp.silk {
                    out.push(line(fp_xform(pl, *a), fp_xform(pl, *bb), 0.15));
                }
                let h = if pl.rot % 2 == 1 { fp.court.x } else { fp.court.y };
                let tp = pl.pos - pt(0.0, h + 1.0);
                for (a, bb) in stroke_text(&c.designator, tp, 1.0, true) {
                    let (a, bb) = if bottom { (pt(2.0 * tp.x - a.x, a.y), pt(2.0 * tp.x - bb.x, bb.y)) } else { (a, bb) };
                    out.push(line(a, bb, 0.15));
                }
            }
        }
        Layer::Outline => {
            let n = b.outline.len();
            for i in 0..n {
                out.push(line(b.outline[i], b.outline[(i + 1) % n], 0.1));
            }
        }
        _ => {}
    }
    out
}

// ---------------------------------------------------------------- stroke font

/// A tiny stroke font (4 wide x 6 tall grid) for silkscreen text.
fn glyph(c: char) -> &'static str {
    match c.to_ascii_uppercase() {
        '0' => "0,0 4,0 4,6 0,6 0,0;0,6 4,0",
        '1' => "1,1 2,0 2,6;1,6 3,6",
        '2' => "0,0 4,0 4,3 0,3 0,6 4,6",
        '3' => "0,0 4,0 4,6 0,6;1,3 4,3",
        '4' => "0,0 0,3 4,3;4,0 4,6",
        '5' => "4,0 0,0 0,3 4,3 4,6 0,6",
        '6' => "4,0 0,0 0,6 4,6 4,3 0,3",
        '7' => "0,0 4,0 2,6",
        '8' => "0,0 4,0 4,6 0,6 0,0;0,3 4,3",
        '9' => "4,3 0,3 0,0 4,0 4,6 0,6",
        'A' => "0,6 0,1 1,0 3,0 4,1 4,6;0,3 4,3",
        'B' => "0,0 3,0 4,1 4,2 3,3 0,3;3,3 4,4 4,5 3,6 0,6 0,0",
        'C' => "4,0 0,0 0,6 4,6",
        'D' => "0,0 3,0 4,1 4,5 3,6 0,6 0,0",
        'E' => "4,0 0,0 0,6 4,6;0,3 3,3",
        'F' => "4,0 0,0 0,6;0,3 3,3",
        'G' => "4,0 0,0 0,6 4,6 4,3 2,3",
        'H' => "0,0 0,6;4,0 4,6;0,3 4,3",
        'I' => "1,0 3,0;2,0 2,6;1,6 3,6",
        'J' => "4,0 4,6 0,6 0,4",
        'K' => "0,0 0,6;4,0 0,3 4,6",
        'L' => "0,0 0,6 4,6",
        'M' => "0,6 0,0 2,3 4,0 4,6",
        'N' => "0,6 0,0 4,6 4,0",
        'O' => "0,0 4,0 4,6 0,6 0,0",
        'P' => "0,6 0,0 4,0 4,3 0,3",
        'Q' => "0,0 4,0 4,6 0,6 0,0;2,4 4,6",
        'R' => "0,6 0,0 4,0 4,3 0,3 4,6",
        'S' => "4,0 0,0 0,3 4,3 4,6 0,6",
        'T' => "0,0 4,0;2,0 2,6",
        'U' => "0,0 0,6 4,6 4,0",
        'V' => "0,0 2,6 4,0",
        'W' => "0,0 1,6 2,3 3,6 4,0",
        'X' => "0,0 4,6;4,0 0,6",
        'Y' => "0,0 2,3 4,0;2,3 2,6",
        'Z' => "0,0 4,0 0,6 4,6",
        '+' => "0,3 4,3;2,1 2,5",
        '-' => "0,3 4,3",
        '.' => "2,5 2,6",
        '?' => "0,1 0,0 4,0 4,3 2,3 2,4;2,5 2,6",
        '_' => "0,6 4,6",
        '/' => "0,6 4,0",
        _ => "",
    }
}

/// Strokes for `text` with cap height `h`, centred horizontally on `at` if `center`.
pub fn stroke_text(text: &str, at: Pt, h: f32, center: bool) -> Vec<(Pt, Pt)> {
    let s = h / 6.0;
    let adv = 5.5 * s;
    let total = text.chars().count() as f32 * adv - 1.5 * s;
    let x0 = if center { at.x - total / 2.0 } else { at.x };
    let y0 = at.y - h / 2.0;
    let mut out = vec![];
    for (i, ch) in text.chars().enumerate() {
        let ox = x0 + i as f32 * adv;
        for stroke in glyph(ch).split(';') {
            let pts: Vec<Pt> = stroke
                .split_whitespace()
                .filter_map(|p| {
                    let mut it = p.split(',');
                    let x: f32 = it.next()?.parse().ok()?;
                    let y: f32 = it.next()?.parse().ok()?;
                    Some(pt(ox + x * s, y0 + y * s))
                })
                .collect();
            for w in pts.windows(2) {
                out.push((w[0], w[1]));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Gerber

fn gc(v: f32) -> i64 {
    (v as f64 * 1_000_000.0).round() as i64
}

fn file_function(layer: Layer, n_cu: usize, idx: usize) -> String {
    match layer {
        Layer::TopCu => "Copper,L1,Top".into(),
        Layer::BotCu => format!("Copper,L{},Bot", n_cu),
        l if l.is_copper() => format!("Copper,L{},Inr", idx + 1),
        Layer::TopMask => "Soldermask,Top".into(),
        Layer::BotMask => "Soldermask,Bot".into(),
        Layer::TopSilk => "Legend,Top".into(),
        Layer::BotSilk => "Legend,Bot".into(),
        Layer::TopPaste => "Paste,Top".into(),
        Layer::BotPaste => "Paste,Bot".into(),
        _ => "Profile,NP".into(),
    }
}

pub fn gerber(prims: &[Prim], function: &str, name: &str) -> String {
    let mut ap: BTreeMap<String, u32> = BTreeMap::new();
    let key = |p: &Prim| -> Option<String> {
        match &p.kind {
            PrimKind::Line { w, .. } => Some(format!("C,{:.4}", w)),
            PrimKind::Flash { size, shape, .. } => Some(match shape {
                PadShape::Round => format!("C,{:.4}", size.x.min(size.y)),
                PadShape::Rect => format!("R,{:.4}X{:.4}", size.x, size.y),
                PadShape::Oval => format!("O,{:.4}X{:.4}", size.x, size.y),
            }),
            PrimKind::Region(_) => None,
        }
    };
    for p in prims {
        if let Some(k) = key(p) {
            let n = ap.len() as u32 + 10;
            ap.entry(k).or_insert(n);
        }
    }
    let mut s = String::new();
    let _ = writeln!(s, "G04 {} generated by CADCraft*", name);
    let _ = writeln!(s, "%TF.GenerationSoftware,CADCraft,CADCraft,0.1*%");
    let _ = writeln!(s, "%TF.FileFunction,{}*%", function);
    let _ = writeln!(s, "%FSLAX46Y46*%");
    let _ = writeln!(s, "%MOMM*%");
    let _ = writeln!(s, "%LPD*%");
    for (k, d) in &ap {
        let _ = writeln!(s, "%ADD{}{}*%", d, k);
    }
    let _ = writeln!(s, "G01*");
    let mut dark = true;
    let mut cur: Option<u32> = None;
    for p in prims {
        if p.dark != dark {
            dark = p.dark;
            let _ = writeln!(s, "%LP{}*%", if dark { "D" } else { "C" });
        }
        if let Some(k) = key(p) {
            let d = ap[&k];
            if cur != Some(d) {
                let _ = writeln!(s, "D{}*", d);
                cur = Some(d);
            }
        }
        match &p.kind {
            PrimKind::Line { a, b, .. } => {
                let _ = writeln!(s, "X{}Y{}D02*", gc(a.x), gc(-a.y));
                let _ = writeln!(s, "X{}Y{}D01*", gc(b.x), gc(-b.y));
            }
            PrimKind::Flash { pos, .. } => {
                let _ = writeln!(s, "X{}Y{}D03*", gc(pos.x), gc(-pos.y));
            }
            PrimKind::Region(poly) => {
                if poly.len() < 3 {
                    continue;
                }
                let _ = writeln!(s, "G36*");
                let _ = writeln!(s, "X{}Y{}D02*", gc(poly[0].x), gc(-poly[0].y));
                for q in poly.iter().skip(1).chain(std::iter::once(&poly[0])) {
                    let _ = writeln!(s, "X{}Y{}D01*", gc(q.x), gc(-q.y));
                }
                let _ = writeln!(s, "G37*");
            }
        }
    }
    let _ = writeln!(s, "M02*");
    s
}

pub fn excellon(doc: &Document, cu: &Copper) -> String {
    let mut tools: BTreeMap<String, Vec<Pt>> = BTreeMap::new();
    for p in cu.pads.iter().filter(|p| p.drill > 0.0) {
        tools.entry(format!("{:.3}", p.drill)).or_default().push(p.pos);
    }
    for v in &doc.board.vias {
        tools.entry(format!("{:.3}", v.drill)).or_default().push(v.pos);
    }
    let mut s = String::from("M48\n; Drill file generated by CADCraft (plated holes)\nMETRIC,TZ\n");
    for (i, (d, _)) in tools.iter().enumerate() {
        let _ = writeln!(s, "T{}C{}", i + 1, d);
    }
    s.push_str("%\nG90\nG05\n");
    for (i, (_, pts)) in tools.iter().enumerate() {
        let _ = writeln!(s, "T{}", i + 1);
        for p in pts {
            let _ = writeln!(s, "X{:.3}Y{:.3}", p.x, -p.y);
        }
    }
    s.push_str("T0\nM30\n");
    s
}

pub struct BomLine {
    pub designators: Vec<String>,
    pub value: String,
    pub footprint: String,
    pub manufacturer: String,
    pub mpn: String,
    pub supplier: String,
    pub supplier_pn: String,
    pub price: f32,
}

pub fn bom(doc: &Document, lib: &Library) -> Vec<BomLine> {
    let mut groups: BTreeMap<(String, String, String), BomLine> = BTreeMap::new();
    for c in &doc.components {
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        if part.mount == Mount::Virtual || c.fields.get("DNP").map(|v| v == "yes").unwrap_or(false) {
            continue;
        }
        let fp = footprint_for(part, &c.footprint).map(|f| f.name).unwrap_or_default();
        let mpn = c.fields.get("MPN").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| part.mpn.clone());
        let e = groups.entry((c.value.clone(), fp.clone(), mpn.clone())).or_insert(BomLine {
            designators: vec![],
            value: c.value.clone(),
            footprint: fp,
            manufacturer: part.manufacturer.clone(),
            mpn,
            supplier: part.supplier.clone(),
            supplier_pn: part.supplier_pn.clone(),
            price: part.price,
        });
        e.designators.push(c.designator.clone());
    }
    let mut v: Vec<BomLine> = groups.into_values().collect();
    for l in v.iter_mut() {
        l.designators.sort_by(|a, b| natural_cmp(a, b));
    }
    v.sort_by(|a, b| natural_cmp(&a.designators[0], &b.designators[0]));
    v
}

fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn bom_csv(lines: &[BomLine]) -> String {
    let mut s = String::from("Item,Designators,Quantity,Value,Footprint,Manufacturer,MPN,Supplier,Supplier part,Unit price,Line total\n");
    for (i, l) in lines.iter().enumerate() {
        let q = l.designators.len();
        let _ = writeln!(s, "{},{},{},{},{},{},{},{},{},{:.3},{:.3}", i + 1, csv(&l.designators.join(" ")), q, csv(&l.value), csv(&l.footprint), csv(&l.manufacturer), csv(&l.mpn), csv(&l.supplier), csv(&l.supplier_pn), l.price, l.price * q as f32);
    }
    s
}

pub fn pnp_csv(doc: &Document, lib: &Library) -> String {
    let mut s = String::from("Designator,Value,Footprint,Mid X (mm),Mid Y (mm),Rotation,Layer\n");
    let mut comps: Vec<&Component> = doc.components.iter().collect();
    comps.sort_by(|a, b| natural_cmp(&a.designator, &b.designator));
    for c in comps {
        let (Some(pl), Some(part)) = (&c.pcb, lib.get(&doc.custom_parts, &c.part)) else { continue };
        if part.mount != Mount::Smd {
            continue;
        }
        let fp = footprint_for(part, &c.footprint).map(|f| f.name).unwrap_or_default();
        let _ = writeln!(s, "{},{},{},{:.3},{:.3},{},{}", c.designator, csv(&c.value), csv(&fp), pl.pos.x, -pl.pos.y, pl.rot as u32 * 90, if pl.bottom { "Bottom" } else { "Top" });
    }
    s
}

pub fn assembly_svg(doc: &Document, lib: &Library, bottom: bool) -> String {
    let bb = doc.board.outline_box().grow(6.0);
    let mut s = String::new();
    let _ = writeln!(s, "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}' width='{}mm' height='{}mm'>", bb.min.x, bb.min.y, bb.w(), bb.h() + 8.0, bb.w(), bb.h() + 8.0);
    let _ = writeln!(s, "<rect x='{}' y='{}' width='{}' height='{}' fill='white'/>", bb.min.x, bb.min.y, bb.w(), bb.h() + 8.0);
    let pts: Vec<String> = doc.board.outline.iter().map(|p| format!("{:.3},{:.3}", p.x, p.y)).collect();
    let _ = writeln!(s, "<polygon points='{}' fill='#f4f1e8' stroke='#222' stroke-width='0.2'/>", pts.join(" "));
    for c in &doc.components {
        let Some(pl) = &c.pcb else { continue };
        if pl.bottom != bottom {
            continue;
        }
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        let Some(fp) = footprint_for(part, &c.footprint) else { continue };
        let h = if pl.rot % 2 == 1 { pt(fp.court.y, fp.court.x) } else { fp.court };
        let _ = writeln!(s, "<rect x='{:.3}' y='{:.3}' width='{:.3}' height='{:.3}' fill='none' stroke='#555' stroke-width='0.12'/>", pl.pos.x - h.x, pl.pos.y - h.y, h.x * 2.0, h.y * 2.0);
        for p in &fp.pads {
            let q = fp_xform(pl, p.pos);
            if p.num == "1" {
                let _ = writeln!(s, "<circle cx='{:.3}' cy='{:.3}' r='0.25' fill='#c33'/>", q.x, q.y);
            }
        }
        let _ = writeln!(s, "<text x='{:.3}' y='{:.3}' font-size='{:.2}' text-anchor='middle' dominant-baseline='middle' font-family='sans-serif'>{}</text>", pl.pos.x, pl.pos.y, (h.x.min(h.y) * 0.9).clamp(0.6, 2.0), c.designator);
    }
    let _ = writeln!(s, "<text x='{}' y='{}' font-size='2.5' font-family='sans-serif'>{} — assembly drawing ({} side)</text>", bb.min.x + 1.0, bb.max.y + 5.0, doc.name, if bottom { "bottom" } else { "top" });
    s.push_str("</svg>\n");
    s
}

// ---------------------------------------------------------------- 3D (STEP / OBJ)

pub struct Solid {
    pub name: String,
    /// Polygon footprint in XY (mm, y down) and z range.
    pub poly: Vec<Pt>,
    pub z0: f32,
    pub z1: f32,
    pub color: [u8; 3],
}

pub fn solids(doc: &Document, lib: &Library) -> Vec<Solid> {
    let t = doc.board.thickness;
    let mut v = vec![Solid { name: "board".into(), poly: doc.board.outline.clone(), z0: 0.0, z1: t, color: doc.board.mask_color }];
    for c in &doc.components {
        let (Some(pl), Some(part)) = (&c.pcb, lib.get(&doc.custom_parts, &c.part)) else { continue };
        let Some(m) = &part.model else { continue };
        let (w, l) = if pl.rot % 2 == 1 { (m.size[1], m.size[0]) } else { (m.size[0], m.size[1]) };
        // Footprint x runs along the part length for two-pin parts.
        let (hx, hy) = if part.symbol.pins.len() == 2 && part.mount == Mount::Smd { (l / 2.0, w / 2.0) } else { (w / 2.0, l / 2.0) };
        let b = Bx::around(pl.pos, pt(hx, hy));
        let (z0, z1) = if pl.bottom { (-m.size[2], 0.0) } else { (t, t + m.size[2]) };
        v.push(Solid { name: c.designator.clone(), poly: b.corners().to_vec(), z0, z1, color: m.color });
    }
    v
}

pub fn step(doc: &Document, lib: &Library) -> String {
    let mut s = String::new();
    let mut n = 0usize;
    let mut e = |s: &mut String, body: String| -> usize {
        n += 1;
        let _ = writeln!(s, "#{}={};", n, body);
        n
    };
    let mut data = String::new();
    let ac = e(&mut data, "APPLICATION_CONTEXT('configuration controlled 3d designs of mechanical parts and assemblies')".into());
    let mc = e(&mut data, format!("MECHANICAL_CONTEXT('',#{},'mechanical')", ac));
    let dc = e(&mut data, format!("DESIGN_CONTEXT('',#{},'design')", ac));
    let pr = e(&mut data, format!("PRODUCT('{0}','{0}','',(#{1}))", doc.name.replace('\'', ""), mc));
    let pdf = e(&mut data, format!("PRODUCT_DEFINITION_FORMATION('','',#{})", pr));
    let pd = e(&mut data, format!("PRODUCT_DEFINITION('design','',#{},#{})", pdf, dc));
    let pds = e(&mut data, format!("PRODUCT_DEFINITION_SHAPE('','',#{})", pd));
    let lu = e(&mut data, "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let au = e(&mut data, "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let su = e(&mut data, "(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let um = e(&mut data, format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#{},'distance_accuracy_value','')", lu));
    let ctx = e(&mut data, format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{},#{},#{}))REPRESENTATION_CONTEXT('',''))", um, lu, au, su));
    let origin = e(&mut data, "CARTESIAN_POINT('',(0.,0.,0.))".into());
    let ax = e(&mut data, format!("AXIS2_PLACEMENT_3D('',#{},$,$)", origin));
    let mut breps = vec![];
    for so in solids(doc, lib) {
        let mut poly = so.poly.clone();
        if poly_area(&poly) < 0.0 {
            poly.reverse();
        }
        let f = |v: f32| format!("{:.4}", v);
        let bot: Vec<usize> = poly.iter().map(|p| e(&mut data, format!("CARTESIAN_POINT('',({},{},{}))", f(p.x), f(-p.y), f(so.z0)))).collect();
        let top: Vec<usize> = poly.iter().map(|p| e(&mut data, format!("CARTESIAN_POINT('',({},{},{}))", f(p.x), f(-p.y), f(so.z1)))).collect();
        let mut faces = vec![];
        let mut face = |data: &mut String, pts: Vec<usize>| {
            let refs: Vec<String> = pts.iter().map(|i| format!("#{}", i)).collect();
            let lp = e(data, format!("POLY_LOOP('',({}))", refs.join(",")));
            let b = e(data, format!("FACE_OUTER_BOUND('',#{},.T.)", lp));
            faces.push(e(data, format!("FACE('',(#{}))", b)));
        };
        let k = poly.len();
        face(&mut data, top.clone());
        face(&mut data, bot.iter().rev().copied().collect());
        for i in 0..k {
            let j = (i + 1) % k;
            face(&mut data, vec![bot[i], bot[j], top[j], top[i]]);
        }
        let refs: Vec<String> = faces.iter().map(|i| format!("#{}", i)).collect();
        let shell = e(&mut data, format!("CLOSED_SHELL('',({}))", refs.join(",")));
        breps.push(e(&mut data, format!("FACETED_BREP('{}',#{})", so.name.replace('\'', ""), shell)));
    }
    let items: Vec<String> = std::iter::once(ax).chain(breps).map(|i| format!("#{}", i)).collect();
    let rep = e(&mut data, format!("FACETED_BREP_SHAPE_REPRESENTATION('',({}),#{})", items.join(","), ctx));
    e(&mut data, format!("SHAPE_DEFINITION_REPRESENTATION(#{},#{})", pds, rep));
    s.push_str("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('CADCraft board model'),'2;1');\n");
    let _ = writeln!(s, "FILE_NAME('{}.step','2026-01-01T00:00:00',('CADCraft'),(''),'CADCraft','CADCraft','');", doc.name.replace('\'', ""));
    s.push_str("FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\nDATA;\n");
    s.push_str(&data);
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    s
}

pub fn obj(doc: &Document, lib: &Library) -> String {
    let mut s = String::from("# CADCraft 3D export\n");
    let mut base = 1usize;
    for so in solids(doc, lib) {
        let _ = writeln!(s, "o {}", so.name);
        let k = so.poly.len();
        for p in &so.poly {
            let _ = writeln!(s, "v {:.4} {:.4} {:.4}", p.x, so.z0, p.y);
        }
        for p in &so.poly {
            let _ = writeln!(s, "v {:.4} {:.4} {:.4}", p.x, so.z1, p.y);
        }
        for t in triangulate(&so.poly) {
            let _ = writeln!(s, "f {} {} {}", base + k + t[0], base + k + t[1], base + k + t[2]);
            let _ = writeln!(s, "f {} {} {}", base + t[2], base + t[1], base + t[0]);
        }
        for i in 0..k {
            let j = (i + 1) % k;
            let _ = writeln!(s, "f {} {} {} {}", base + i, base + j, base + k + j, base + k + i);
        }
        base += 2 * k;
    }
    s
}

/// Write the whole fabrication package into `dir`. Returns (file name, bytes) per file.
pub fn write_package(dir: &std::path::Path, doc: &Document, lib: &Library, cu: &Copper) -> std::io::Result<Vec<(String, usize)>> {
    std::fs::create_dir_all(dir)?;
    let mut files: Vec<(String, String)> = vec![];
    let cus = doc.board.copper();
    let base = doc.name.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_");
    for (i, l) in cus.iter().enumerate() {
        let ext = match l {
            Layer::TopCu => "GTL".to_string(),
            Layer::BotCu => "GBL".to_string(),
            _ => format!("G{}", i + 1),
        };
        files.push((format!("{}.{}", base, ext), gerber(&layer_prims(doc, lib, cu, *l), &file_function(*l, cus.len(), i), l.name())));
    }
    for (l, ext) in [(Layer::TopMask, "GTS"), (Layer::BotMask, "GBS"), (Layer::TopSilk, "GTO"), (Layer::BotSilk, "GBO"), (Layer::TopPaste, "GTP"), (Layer::BotPaste, "GBP"), (Layer::Outline, "GKO")] {
        files.push((format!("{}.{}", base, ext), gerber(&layer_prims(doc, lib, cu, l), &file_function(l, cus.len(), 0), l.name())));
    }
    files.push((format!("{}.DRL", base), excellon(doc, cu)));
    files.push((format!("{}-BOM.csv", base), bom_csv(&bom(doc, lib))));
    files.push((format!("{}-PickAndPlace.csv", base), pnp_csv(doc, lib)));
    files.push((format!("{}-Assembly-Top.svg", base), assembly_svg(doc, lib, false)));
    files.push((format!("{}-Assembly-Bottom.svg", base), assembly_svg(doc, lib, true)));
    let mut out = vec![];
    for (n, c) in files {
        std::fs::write(dir.join(&n), c.as_bytes())?;
        out.push((n, c.len()));
    }
    Ok(out)
}
