//! Project templates and example circuits.

use super::geom::*;
use super::library::*;
use super::model::*;
use super::netlist::*;
use super::ops;

pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub level: &'static str,
}

pub fn templates() -> Vec<Template> {
    vec![
        Template { id: "blank", name: "Blank project", blurb: "An empty schematic and a 50 × 40 mm two-layer board.", level: "Any" },
        Template { id: "led", name: "LED starter", blurb: "A connector, a resistor and an LED. The tutorial board: parts are placed, you draw the tracks.", level: "Beginner" },
        Template { id: "555", name: "555 blinker", blurb: "Classic astable 555 timer flashing an LED. Two sheets, net labels, decoupling.", level: "Intermediate" },
        Template { id: "reg", name: "3.3 V power module", blurb: "5 V in, 3.3 V out with an AMS1117 regulator, capacitors and a power LED.", level: "Intermediate" },
    ]
}

fn place(doc: &mut Document, lib: &Library, part: &str, sheet: Id, x: f32, y: f32, rot: u8, value: Option<&str>) -> Id {
    let id = ops::add_component(doc, lib, part, sheet, pt(x, y)).expect("template part");
    let c = doc.comp_mut(id).unwrap();
    c.rot = rot;
    if let Some(v) = value {
        c.value = v.to_string();
    }
    id
}

pub fn pin_pos(doc: &Document, lib: &Library, id: Id, num: &str) -> Pt {
    let c = doc.comp(id).unwrap();
    let part = lib.get(&doc.custom_parts, &c.part).unwrap();
    let p = part.symbol.pins.iter().find(|p| p.num == num).unwrap();
    sch_pin_pos(c, p)
}

pub fn pin_dir(doc: &Document, lib: &Library, id: Id, num: &str) -> u8 {
    let c = doc.comp(id).unwrap();
    let part = lib.get(&doc.custom_parts, &c.part).unwrap();
    let p = part.symbol.pins.iter().find(|p| p.num == num).unwrap();
    sch_pin_dir(c, p)
}

pub fn dir_vec(d: u8) -> Pt {
    match d % 4 {
        0 => pt(1.0, 0.0),
        1 => pt(0.0, -1.0),
        2 => pt(-1.0, 0.0),
        _ => pt(0.0, 1.0),
    }
}

fn wire(doc: &mut Document, sheet: Id, pts: &[Pt]) {
    for w in pts.windows(2) {
        let id = doc.new_id();
        doc.sheet_mut(sheet).unwrap().wires.push(Wire { id, a: w[0], b: w[1] });
    }
}

fn stub(doc: &mut Document, lib: &Library, sheet: Id, comp: Id, num: &str, name: &str) {
    let p = pin_pos(doc, lib, comp, num);
    let e = p + dir_vec(pin_dir(doc, lib, comp, num)) * 10.0;
    wire(doc, sheet, &[p, e]);
    let id = doc.new_id();
    doc.sheet_mut(sheet).unwrap().labels.push(NetLabel::new(id, e, name.into()));
}

pub fn build(id: &str, name: &str, lib: &Library) -> Document {
    match id {
        "led" => led(name, lib),
        "555" => blinker(name, lib),
        "reg" => regulator(name, lib),
        _ => Document::new(name, 50.0, 40.0, 2),
    }
}

fn led(name: &str, lib: &Library) -> Document {
    let mut d = Document::new(name, 30.0, 20.0, 2);
    let s = d.sheets[0].id;
    let j1 = place(&mut d, lib, "header-1x2", s, 150.0, 200.0, 0, Some("Power in"));
    let r1 = place(&mut d, lib, "res-axial", s, 260.0, 190.0, 0, Some("330"));
    let d1 = place(&mut d, lib, "led-3mm", s, 360.0, 190.0, 0, None);
    let g1 = place(&mut d, lib, "pwr-gnd", s, 420.0, 240.0, 0, None);
    let g2 = place(&mut d, lib, "pwr-gnd", s, 200.0, 240.0, 0, None);
    let v1 = place(&mut d, lib, "pwr-5v", s, 205.0, 160.0, 0, None);
    let _ = (g1, g2);
    let (j1a, j1b) = (pin_pos(&d, lib, j1, "1"), pin_pos(&d, lib, j1, "2"));
    let (r1a, r1b) = (pin_pos(&d, lib, r1, "1"), pin_pos(&d, lib, r1, "2"));
    let (da, dk) = (pin_pos(&d, lib, d1, "2"), pin_pos(&d, lib, d1, "1"));
    let vp = pin_pos(&d, lib, v1, "1");
    wire(&mut d, s, &[j1a, r1a]);
    wire(&mut d, s, &[r1b, da]);
    wire(&mut d, s, &[dk, pt(420.0, dk.y), pt(420.0, 240.0)]);
    wire(&mut d, s, &[j1b, pt(200.0, j1b.y), pt(200.0, 240.0)]);
    wire(&mut d, s, &[vp, pt(vp.x, j1a.y)]);
    ops::update_board(&mut d, lib);
    let set = |d: &mut Document, id: Id, x: f32, y: f32, rot: u8| {
        if let Some(pl) = d.comp_mut(id).and_then(|c| c.pcb.as_mut()) {
            pl.pos = pt(x, y);
            pl.rot = rot;
        }
    };
    set(&mut d, j1, 4.0, 10.0, 0);
    set(&mut d, r1, 15.0, 6.0, 0);
    set(&mut d, d1, 24.0, 12.0, 0);
    d
}

fn blinker(name: &str, lib: &Library) -> Document {
    let mut d = Document::new(name, 40.0, 30.0, 2);
    let s = d.sheets[0].id;
    let u1 = place(&mut d, lib, "ne555-dip", s, 400.0, 300.0, 0, None);
    for (n, l) in [("2", "TIMING"), ("6", "TIMING"), ("5", "CV"), ("4", "+5V"), ("3", "OUT"), ("7", "DIS"), ("8", "+5V"), ("1", "GND")] {
        stub(&mut d, lib, s, u1, n, l);
    }
    let r1 = place(&mut d, lib, "res-0805", s, 200.0, 200.0, 1, Some("1k"));
    stub(&mut d, lib, s, r1, "2", "+5V");
    stub(&mut d, lib, s, r1, "1", "DIS");
    let r2 = place(&mut d, lib, "res-0805", s, 200.0, 300.0, 1, Some("47k"));
    stub(&mut d, lib, s, r2, "2", "DIS");
    stub(&mut d, lib, s, r2, "1", "TIMING");
    let c1 = place(&mut d, lib, "cap-elec", s, 200.0, 420.0, 3, Some("10uF"));
    stub(&mut d, lib, s, c1, "1", "TIMING");
    stub(&mut d, lib, s, c1, "2", "GND");
    let c2 = place(&mut d, lib, "cap-0805", s, 290.0, 420.0, 3, Some("10nF"));
    stub(&mut d, lib, s, c2, "1", "CV");
    stub(&mut d, lib, s, c2, "2", "GND");
    let c3 = place(&mut d, lib, "cap-0805", s, 560.0, 420.0, 3, Some("100nF"));
    stub(&mut d, lib, s, c3, "1", "+5V");
    stub(&mut d, lib, s, c3, "2", "GND");
    let j1 = place(&mut d, lib, "header-1x2", s, 600.0, 200.0, 0, Some("5V in"));
    let v = place(&mut d, lib, "pwr-5v", s, 660.0, 170.0, 0, None);
    let g = place(&mut d, lib, "pwr-gnd", s, 680.0, 230.0, 0, None);
    let (ja, jb) = (pin_pos(&d, lib, j1, "1"), pin_pos(&d, lib, j1, "2"));
    let vp = pin_pos(&d, lib, v, "1");
    let gp = pin_pos(&d, lib, g, "1");
    wire(&mut d, s, &[ja, pt(vp.x, ja.y), vp]);
    wire(&mut d, s, &[jb, pt(gp.x, jb.y), gp]);
    // Second sheet: the LED output stage, a child of the main sheet.
    let s2 = d.new_id();
    d.sheets.push(Sheet { id: s2, name: "LED output".into(), parent: Some(s), wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] });
    let r3 = place(&mut d, lib, "res-0805", s2, 300.0, 200.0, 0, Some("470"));
    stub(&mut d, lib, s2, r3, "1", "OUT");
    let d1 = place(&mut d, lib, "led-0805", s2, 420.0, 200.0, 0, None);
    let (rb, da) = (pin_pos(&d, lib, r3, "2"), pin_pos(&d, lib, d1, "2"));
    wire(&mut d, s2, &[rb, da]);
    stub(&mut d, lib, s2, d1, "1", "GND");
    let t = d.new_id();
    d.sheets[0].texts.push(SheetText { id: t, pos: pt(150.0, 120.0), text: "Astable 555: f ≈ 1.44 / ((R1 + 2·R2) · C1) ≈ 1.5 Hz".into() });
    ops::place_on_board(&mut d, lib);
    d
}

fn regulator(name: &str, lib: &Library) -> Document {
    let mut d = Document::new(name, 35.0, 25.0, 2);
    let s = d.sheets[0].id;
    let j1 = place(&mut d, lib, "header-1x2", s, 100.0, 200.0, 0, Some("5V in"));
    stub(&mut d, lib, s, j1, "1", "+5V");
    stub(&mut d, lib, s, j1, "2", "GND");
    let u1 = place(&mut d, lib, "ams1117-33", s, 300.0, 200.0, 0, None);
    for (n, l) in [("3", "+5V"), ("2", "+3V3"), ("4", "+3V3"), ("1", "GND")] {
        stub(&mut d, lib, s, u1, n, l);
    }
    let c1 = place(&mut d, lib, "cap-0603", s, 200.0, 300.0, 3, Some("10uF"));
    stub(&mut d, lib, s, c1, "1", "+5V");
    stub(&mut d, lib, s, c1, "2", "GND");
    let c2 = place(&mut d, lib, "cap-0603", s, 400.0, 300.0, 3, Some("22uF"));
    stub(&mut d, lib, s, c2, "1", "+3V3");
    stub(&mut d, lib, s, c2, "2", "GND");
    let r1 = place(&mut d, lib, "res-0603", s, 500.0, 190.0, 0, Some("1k"));
    stub(&mut d, lib, s, r1, "1", "+3V3");
    let d1 = place(&mut d, lib, "led-0805", s, 600.0, 190.0, 0, None);
    let (rb, da) = (pin_pos(&d, lib, r1, "2"), pin_pos(&d, lib, d1, "2"));
    wire(&mut d, s, &[rb, da]);
    stub(&mut d, lib, s, d1, "1", "GND");
    let j2 = place(&mut d, lib, "header-1x2", s, 700.0, 300.0, 0, Some("3V3 out"));
    stub(&mut d, lib, s, j2, "1", "+3V3");
    stub(&mut d, lib, s, j2, "2", "GND");
    ops::place_on_board(&mut d, lib);
    d
}
