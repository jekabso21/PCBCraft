//! Electrical rule check (ERC), design rule check (DRC), design assistant and
//! manufacturing readiness. Every finding explains what is wrong and how to fix it.

use super::geom::*;
use super::library::*;
use super::model::*;
use super::netlist::*;
use std::collections::{HashMap, HashSet};

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Tip,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Tip => "Suggestion",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Where {
    Sheet(Id),
    Board,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    NoConnect(Id, Pt),
    Annotate,
    MoveNear(Id, Pt),
    WidenTrack(Id, f32),
    PlaceOnBoard,
    SetViaRules,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub sev: Severity,
    pub code: &'static str,
    pub title: String,
    pub explain: String,
    pub fix: String,
    pub at: Where,
    pub pos: Pt,
    pub items: Vec<Sel>,
    pub action: Option<(String, Fix)>,
}

fn issue(sev: Severity, code: &'static str, title: String, explain: &str, fix: &str, at: Where, pos: Pt) -> Issue {
    Issue { sev, code, title, explain: explain.into(), fix: fix.into(), at, pos, items: vec![], action: None }
}

fn parse_volts(s: &str) -> Option<f32> {
    // "+12V", "+3V3", "5V", "16 V"
    let t = s.trim().trim_start_matches('+').replace(' ', "").to_uppercase();
    if let Some(i) = t.find('V') {
        let (a, b) = t.split_at(i);
        let b = &b[1..];
        let a: f32 = a.parse().ok()?;
        if !b.is_empty() {
            let frac: f32 = format!("0.{}", b).parse().ok()?;
            return Some(a + frac);
        }
        return Some(a);
    }
    None
}

/// A pin of a component by number, looking through all units of a multi-unit part.
pub fn sym_pin<'a>(doc: &'a Document, lib: &'a Library, cid: Id, num: &str) -> Option<&'a SymPin> {
    doc.components.iter().filter(|c| c.owner() == cid).find_map(|c| lib.get(&doc.custom_parts, &c.part).and_then(|p| p.symbol.pins.iter().find(|p| p.num == num)))
}

pub fn erc(doc: &Document, lib: &Library, info: &NetInfo) -> Vec<Issue> {
    let mut out = vec![];
    for (cid, num, pos, sheet) in &info.unconnected_pins {
        let Some(c) = doc.comp(*cid) else { continue };
        let Some(sp) = sym_pin(doc, lib, *cid, num) else { continue };
        if sp.etype == PinType::NoConnect {
            continue;
        }
        let critical = matches!(sp.etype, PinType::Input | PinType::PowerIn);
        let mut i = issue(
            if critical { Severity::Error } else { Severity::Warning },
            "ERC-UNCONNECTED",
            format!("Pin {} ({}) of {} is not connected", num, sp.name, c.designator),
            if critical {
                "This pin expects a signal or power. Left floating, it can pick up noise and make the circuit behave randomly or not start at all."
            } else {
                "Nothing is attached to this pin. If that is intended, mark it so the checker (and other people) know it was on purpose."
            },
            "Draw a wire from the pin to where it should go, or place a no-connect flag (X) on it if it is unused.",
            Where::Sheet(*sheet),
            *pos,
        );
        i.items.push(Sel::Comp(*cid));
        i.action = Some(("Mark as unused".into(), Fix::NoConnect(*sheet, *pos)));
        out.push(i);
    }
    // Designators
    let mut seen: HashMap<String, Id> = HashMap::new();
    let mut unannotated = 0;
    for c in &doc.components {
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else {
            let mut i = issue(Severity::Error, "ERC-NOPART", format!("{} uses a part that is not in the library", c.designator), "The library entry this component points to was removed or renamed, so its pins and footprint are unknown.", "Replace it with a part from the library.", Where::Sheet(c.sheet), c.pos);
            i.items.push(Sel::Comp(c.id));
            out.push(i);
            continue;
        };
        if part.power_port {
            continue;
        }
        if c.designator.ends_with('?') {
            unannotated += 1;
            continue;
        }
        if c.unit_of.is_some() {
            // Another unit of a part already counted (U1A, U1B … share "U1").
            continue;
        }
        if let Some(other) = seen.insert(c.designator.to_uppercase(), c.id) {
            let mut i = issue(Severity::Error, "ERC-DUPREF", format!("Two components are both called {}", c.designator), "Each component needs a unique name (designator). The factory and the board editor use it to tell parts apart.", "Run Annotate to renumber automatically, or rename one of them in the inspector.", Where::Sheet(c.sheet), c.pos);
            i.items = vec![Sel::Comp(c.id), Sel::Comp(other)];
            i.action = Some(("Renumber all".into(), Fix::Annotate));
            out.push(i);
        }
        if part.mount != Mount::Virtual && footprint_for(part, &c.footprint).is_none() {
            let mut i = issue(Severity::Error, "ERC-NOFOOTPRINT", format!("{} has no footprint", c.designator), "A footprint is the copper pattern the part is soldered to. Without one, the part cannot appear on the board.", "Choose a footprint for it in the inspector.", Where::Sheet(c.sheet), c.pos);
            i.items.push(Sel::Comp(c.id));
            out.push(i);
        }
    }
    if unannotated > 0 {
        let mut i = issue(Severity::Warning, "ERC-ANNOTATE", format!("{} component(s) still have a '?' in their name", unannotated), "New parts get a placeholder like R? until they are numbered. The board and parts list need real names such as R1, R2.", "Click Renumber to name every part automatically.", Where::None, pt(0.0, 0.0));
        i.action = Some(("Renumber".into(), Fix::Annotate));
        out.push(i);
    }
    for (sheet, lid) in &info.lonely_labels {
        if let Some(l) = doc.sheet(*sheet).and_then(|s| s.labels.iter().find(|l| l.id == *lid)) {
            out.push(issue(Severity::Warning, "ERC-LABEL", format!("Net label '{}' is not attached to anything", l.name), "A net label only joins things when it sits on a wire or pin. This one is floating in space.", "Move the label onto the end of a wire or a pin.", Where::Sheet(*sheet), l.pos));
        }
    }
    for cid in &info.lonely_power {
        if let Some(c) = doc.comp(*cid) {
            let mut i = issue(Severity::Warning, "ERC-POWER", format!("{} symbol is not connected", c.value), "Power symbols join every place with the same name, but this one has no wire attached.", "Connect it with a wire or delete it.", Where::Sheet(c.sheet), c.pos);
            i.items.push(Sel::Comp(*cid));
            out.push(i);
        }
    }
    for (sheet, p) in &info.dangling_wire_ends {
        out.push(issue(Severity::Warning, "ERC-DANGLING", "A wire ends without connecting".into(), "One end of this wire touches nothing. It may be meant to reach a pin a little further away.", "Drag the wire end onto a pin, or delete the stray piece.", Where::Sheet(*sheet), *p));
    }
    // Pin-type checks per net.
    let mut has_power_port: HashSet<String> = HashSet::new();
    for c in &doc.components {
        if let Some(part) = lib.get(&doc.custom_parts, &c.part) {
            if part.power_port {
                has_power_port.insert(c.value.clone());
            }
        }
    }
    for net in &info.nets {
        let mut types = vec![];
        for (cid, num) in &net.pins {
            // Look through every unit of the part for the pin.
            let found = doc.components.iter().filter(|c| c.owner() == *cid).find_map(|c| lib.get(&doc.custom_parts, &c.part).and_then(|part| part.symbol.pins.iter().find(|p| &p.num == num)).map(|p| (c, p)));
            if let Some((c, p)) = found {
                types.push((p.etype, c, p));
            }
        }
        let outputs: Vec<_> = types.iter().filter(|t| t.0 == PinType::Output).collect();
        if outputs.len() >= 2 {
            let mut i = issue(Severity::Error, "ERC-OUTPUTS", format!("Net {} is driven by {} outputs", net.name, outputs.len()), "Two outputs wired together fight each other: when one drives high and the other low, a large current flows and can damage both chips.", "Keep only one output on this net, or put a resistor between them.", Where::Sheet(outputs[0].1.sheet), sch_pin_pos(outputs[0].1, outputs[0].2));
            i.items = outputs.iter().map(|t| Sel::Comp(t.1.id)).collect();
            out.push(i);
        }
        let pin_in: Vec<_> = types.iter().filter(|t| t.0 == PinType::PowerIn).collect();
        let driven = has_power_port.contains(&net.name) || types.iter().any(|t| matches!(t.0, PinType::PowerOut | PinType::Passive | PinType::Bidir | PinType::Output));
        if !pin_in.is_empty() && !driven {
            let t = pin_in[0];
            let mut i = issue(Severity::Error, "ERC-UNPOWERED", format!("{} pin of {} has nothing powering it", t.2.name, t.1.designator), "This is a power input, but nothing on its net supplies power (no supply symbol, regulator or connector).", "Connect it to a supply symbol such as VCC or GND, or to a regulator output.", Where::Sheet(t.1.sheet), sch_pin_pos(t.1, t.2));
            i.items.push(Sel::Comp(t.1.id));
            out.push(i);
        }
        if net.pins.len() == 1 && net.named && !has_power_port.contains(&net.name) {
            let (c, p) = (types.get(0).map(|t| t.1), types.get(0).map(|t| t.2));
            if let (Some(c), Some(p)) = (c, p) {
                out.push(issue(Severity::Warning, "ERC-SINGLE", format!("Net {} only reaches one pin", net.name), "A net label joins every place that has the same name. Only one pin uses this name, so the connection goes nowhere. Check for a typo.", "Add the same label where the other end should be, or fix the spelling.", Where::Sheet(c.sheet), sch_pin_pos(c, p)));
            }
        }
    }
    // Component-level intelligence.
    let volts_of = |net: &str| parse_volts(net);
    for c in &doc.components {
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        let net_of = |num: &str| info.pin_net.get(&(c.id, num.to_string())).cloned().unwrap_or_default();
        if c.part.starts_with("cap") {
            let rating = part.specs.iter().find(|s| s.0 == "Voltage").and_then(|s| parse_volts(&s.1));
            let n1 = net_of(&part.symbol.pins[0].num);
            let n2 = net_of(&part.symbol.pins[1].num);
            let v = volts_of(&n1).unwrap_or(0.0).max(volts_of(&n2).unwrap_or(0.0));
            if let Some(r) = rating {
                if v > 0.0 && r < v * 1.25 {
                    let mut i = issue(Severity::Warning, "ERC-VRATING", format!("{} is rated {} V but sits on a {} V net", c.designator, r, v), "Capacitors should be rated at least 25% above the voltage they see. Running close to the limit shortens their life; above it they can fail short.", "Pick a capacitor with a higher voltage rating in the inspector.", Where::Sheet(c.sheet), c.pos);
                    i.items.push(Sel::Comp(c.id));
                    out.push(i);
                }
            }
            if part.symbol.shape == SymShape::PolarCap {
                let plus = net_of("1");
                let minus = net_of("2");
                if (plus == "GND" && !minus.is_empty() && minus != "GND") || (volts_of(&minus).unwrap_or(0.0) > volts_of(&plus).unwrap_or(0.0) && plus != "") {
                    let mut i = issue(Severity::Error, "ERC-POLARITY", format!("{} is connected backwards", c.designator), "Electrolytic capacitors are polarised. Reversed, they heat up and can burst.", "Rotate the capacitor 180° so + goes to the higher voltage.", Where::Sheet(c.sheet), c.pos);
                    i.items.push(Sel::Comp(c.id));
                    out.push(i);
                }
            }
        }
        if part.symbol.shape == SymShape::Led {
            let a = net_of("2");
            let k = net_of("1");
            if has_power_port.contains(&a) && a != "GND" && (k == "GND" || has_power_port.contains(&k)) {
                let mut i = issue(Severity::Error, "ERC-LEDRES", format!("{} has no current-limiting resistor", c.designator), "An LED connected straight across a supply draws as much current as it can and burns out within seconds.", "Put a resistor (for example 330 Ω to 1 kΩ) in series with the LED.", Where::Sheet(c.sheet), c.pos);
                i.items.push(Sel::Comp(c.id));
                out.push(i);
            }
        }
        if c.designator.starts_with('U') {
            let power_pins: Vec<&SymPin> = part.symbol.pins.iter().filter(|p| p.etype == PinType::PowerIn && !p.name.to_uppercase().contains("GND") && p.name != "V-").collect();
            for p in power_pins.iter().take(1) {
                let n = net_of(&p.num);
                if n.is_empty() {
                    continue;
                }
                let has_cap = doc.components.iter().any(|o| o.part.starts_with("cap") && info.pin_net.iter().any(|((cid, _), nn)| *cid == o.id && *nn == n));
                if !has_cap {
                    let mut i = issue(Severity::Tip, "ASSIST-DECOUPLE", format!("{} has no decoupling capacitor on {}", c.designator, n), "Chips draw short bursts of current. A 100 nF capacitor right next to the power pin smooths them out; without it, chips can reset or misbehave.", "Add a 100 nF capacitor between this power net and GND, close to the chip.", Where::Sheet(c.sheet), c.pos);
                    i.items.push(Sel::Comp(c.id));
                    out.push(i);
                }
            }
        }
    }
    out
}

struct CuItem {
    shape: Shape,
    layers: Vec<Layer>,
    net: String,
    sel: Option<Sel>,
    label: String,
    bx: Bx,
}

pub fn drc(doc: &Document, lib: &Library, info: &NetInfo, cu: &Copper) -> Vec<Issue> {
    let mut out = vec![];
    let b = &doc.board;
    let r = &doc.rules;
    let layers = b.copper();
    if b.outline.len() < 3 {
        out.push(issue(Severity::Error, "DRC-OUTLINE", "The board has no outline".into(), "The outline tells the factory where to cut the board. Without it they cannot make it.", "Use the Board outline tool to draw the board shape.", Where::Board, pt(0.0, 0.0)));
    }
    let mut items: Vec<CuItem> = vec![];
    let des: HashMap<Id, String> = doc.components.iter().map(|c| (c.id, c.designator.clone())).collect();
    for p in &cu.pads {
        let s = p.shape_geom();
        items.push(CuItem { bx: shape_bx(&s), shape: s, layers: layers.iter().copied().filter(|l| p.on(*l)).collect(), net: p.net.clone(), sel: Some(Sel::Comp(p.comp)), label: format!("pad {}.{}", des.get(&p.comp).cloned().unwrap_or_default(), p.num) });
    }
    for t in &b.tracks {
        let s = Shape::Cap(t.a, t.b, t.width / 2.0);
        items.push(CuItem { bx: shape_bx(&s), shape: s, layers: vec![t.layer], net: t.net.clone(), sel: Some(Sel::Track(t.id)), label: "track".into() });
        if t.width + 1e-4 < r.min_track {
            let mut i = issue(Severity::Error, "DRC-WIDTH", format!("Track is {:.2} mm wide, the minimum is {:.2} mm", t.width, r.min_track), "Very thin tracks may be etched away or break; the factory cannot reliably make them.", "Widen the track in the inspector.", Where::Board, (t.a + t.b) * 0.5);
            i.items.push(Sel::Track(t.id));
            i.action = Some(("Widen to minimum".into(), Fix::WidenTrack(t.id, r.min_track)));
            out.push(i);
        } else if let Some(cl) = r.class_for(&t.net) {
            if t.width + 1e-4 < cl.track_width {
                let mut i = issue(Severity::Warning, "DRC-CLASSWIDTH", format!("{} track is thinner than its '{}' class ({:.2} mm)", t.net, cl.name, cl.track_width), "Power nets carry more current. A thin track heats up and drops voltage.", "Widen the track to the class width.", Where::Board, (t.a + t.b) * 0.5);
                i.items.push(Sel::Track(t.id));
                i.action = Some(("Widen".into(), Fix::WidenTrack(t.id, cl.track_width)));
                out.push(i);
            }
        }
    }
    for v in &b.vias {
        let s = Shape::Cap(v.pos, v.pos, v.dia / 2.0);
        items.push(CuItem { bx: shape_bx(&s), shape: s, layers: layers.clone(), net: v.net.clone(), sel: Some(Sel::Via(v.id)), label: "via".into() });
        if v.drill + 1e-4 < r.min_drill {
            let mut i = issue(Severity::Error, "DRC-DRILL", format!("Via hole {:.2} mm is below the {:.2} mm minimum", v.drill, r.min_drill), "Small drills break easily, so factories set a minimum hole size.", "Enlarge the via hole in the inspector.", Where::Board, v.pos);
            i.items.push(Sel::Via(v.id));
            out.push(i);
        }
        if (v.dia - v.drill) / 2.0 + 1e-4 < r.min_annular {
            let mut i = issue(Severity::Error, "DRC-RING", format!("Via copper ring is only {:.2} mm", (v.dia - v.drill) / 2.0), "The annular ring is the copper left around a hole. If drilling is slightly off-centre, a thin ring breaks the connection.", "Increase the via diameter or reduce its hole.", Where::Board, v.pos);
            i.items.push(Sel::Via(v.id));
            out.push(i);
        }
    }
    // Clearance, with a coarse grid to keep large boards fast.
    let cell = 4.0;
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        let bb = it.bx.grow(0.5);
        for gx in (bb.min.x / cell).floor() as i32..=(bb.max.x / cell).floor() as i32 {
            for gy in (bb.min.y / cell).floor() as i32..=(bb.max.y / cell).floor() as i32 {
                grid.entry((gx, gy)).or_default().push(i);
            }
        }
    }
    let mut done: HashSet<(usize, usize)> = HashSet::new();
    let mut reported = 0;
    type PairKey = ((String, String), (String, String), i32, i32, bool);
    let mut merged: HashMap<PairKey, (usize, f32)> = HashMap::new();
    for (_, list) in grid.iter() {
        for x in 0..list.len() {
            for y in x + 1..list.len() {
                let (i, j) = (list[x].min(list[y]), list[x].max(list[y]));
                if !done.insert((i, j)) {
                    continue;
                }
                let (a, bb) = (&items[i], &items[j]);
                if !a.net.is_empty() && a.net == bb.net {
                    continue;
                }
                if a.sel == bb.sel && matches!(a.sel, Some(Sel::Comp(_))) && a.net.is_empty() && bb.net.is_empty() {
                    continue;
                }
                if !a.layers.iter().any(|l| bb.layers.contains(l)) {
                    continue;
                }
                let need = r.clearance_for(&a.net, &bb.net);
                if !a.bx.grow(need).overlaps(&bb.bx) {
                    continue;
                }
                let d = shape_dist(&a.shape, &bb.shape);
                // Pads inside one part keep the spacing its footprint defines; only a real
                // short between them is reported. 2 µm of tolerance absorbs rounding.
                let same_part = a.sel == bb.sel && matches!(a.sel, Some(Sel::Comp(_)));
                if same_part && d > 0.0 {
                    continue;
                }
                if d + 2e-3 < need {
                    let pos = a.bx.center() * 0.5 + bb.bx.center() * 0.5;
                    // The same two things too close at the same spot (a curved track is many
                    // short pieces) are one finding: keep the tightest gap, highlight every piece.
                    let (ka, kb) = ((a.label.clone(), a.net.clone()), (bb.label.clone(), bb.net.clone()));
                    let (k1, k2) = if ka <= kb { (ka, kb) } else { (kb, ka) };
                    let key = (k1, k2, (pos.x / 2.0).floor() as i32, (pos.y / 2.0).floor() as i32, d <= 0.0);
                    if let Some((idx, old)) = merged.get_mut(&key) {
                        let iss: &mut Issue = &mut out[*idx];
                        for s in [a.sel.clone(), bb.sel.clone()].into_iter().flatten() {
                            if !iss.items.contains(&s) {
                                iss.items.push(s);
                            }
                        }
                        if d < *old && d > 0.0 {
                            *old = d;
                            iss.title = format!("{} and {} are {:.2} mm apart (need {:.2} mm)", a.label, bb.label, d, need);
                        }
                        continue;
                    }
                    reported += 1;
                    if reported > 200 {
                        continue;
                    }
                    merged.insert(key, (out.len(), d));
                    let na = if a.net.is_empty() { "no net".to_string() } else { a.net.clone() };
                    let nb = if bb.net.is_empty() { "no net".to_string() } else { bb.net.clone() };
                    let mut iss = if d <= 0.0 {
                        issue(Severity::Error, "DRC-SHORT", format!("Short circuit: {} ({}) touches {} ({})", a.label, na, bb.label, nb), "Copper of two different nets overlaps, so they are electrically joined. The circuit will not work and may be damaged.", "Move or reroute one of them so they no longer touch.", Where::Board, pos)
                    } else {
                        issue(Severity::Error, "DRC-CLEARANCE", format!("{} and {} are {:.2} mm apart (need {:.2} mm)", a.label, bb.label, d, need), "Copper of different nets must keep a gap. Too close and the factory may bridge them, or high voltages can arc across.", "Move one of them further away or use a thinner track.", Where::Board, pos)
                    };
                    iss.items = [a.sel.clone(), bb.sel.clone()].into_iter().flatten().collect();
                    out.push(iss);
                }
            }
        }
    }
    // Board edge.
    if b.outline.len() >= 3 {
        let n = b.outline.len();
        for it in &items {
            let c = it.bx.center();
            let inside = point_in_poly(c, &b.outline);
            let mut d = f32::MAX;
            for k in 0..n {
                let (p, q) = (b.outline[k], b.outline[(k + 1) % n]);
                d = d.min(shape_dist(&it.shape, &Shape::Cap(p, q, 0.0)));
            }
            if !inside || d + 1e-4 < r.edge_clearance {
                if let Some(Sel::Comp(_)) = it.sel {
                    continue; // reported once per component below
                }
                let mut i = issue(Severity::Error, "DRC-EDGE", format!("{} is too close to the board edge", it.label), "The factory cuts the board with a small tolerance. Copper too close to the edge can be cut or exposed.", "Move it further inside the outline.", Where::Board, c);
                i.items = it.sel.iter().cloned().collect();
                out.push(i);
            }
        }
        for c in &doc.components {
            let Some(pl) = &c.pcb else { continue };
            if !point_in_poly(pl.pos, &b.outline) {
                let mut i = issue(Severity::Warning, "DRC-OFFBOARD", format!("{} is outside the board", c.designator), "Parts must sit inside the board outline to be manufactured and assembled.", "Drag it onto the board, or use 'Place parts on board'.", Where::Board, pl.pos);
                i.items.push(Sel::Comp(c.id));
                i.action = Some(("Place parts on board".into(), Fix::PlaceOnBoard));
                out.push(i);
            }
        }
    }
    // Hole to hole.
    let mut holes: Vec<(Pt, f32, Option<Sel>)> = cu.pads.iter().filter(|p| p.drill > 0.0).map(|p| (p.pos, p.drill, Some(Sel::Comp(p.comp)))).collect();
    holes.extend(b.vias.iter().map(|v| (v.pos, v.drill, Some(Sel::Via(v.id)))));
    for i in 0..holes.len() {
        for j in i + 1..holes.len() {
            let gap = holes[i].0.dist(holes[j].0) - holes[i].1 / 2.0 - holes[j].1 / 2.0;
            if gap < r.hole_to_hole && holes[i].2 != holes[j].2 {
                let mut iss = issue(Severity::Error, "DRC-HOLES", format!("Two drill holes are only {:.2} mm apart", gap.max(0.0)), "Holes drilled too close together can crack the board material between them.", "Move the via or part so the holes are further apart.", Where::Board, holes[i].0);
                iss.items = [holes[i].2.clone(), holes[j].2.clone()].into_iter().flatten().collect();
                out.push(iss);
            }
        }
    }
    // Courtyards.
    let mut courts: Vec<(Id, Bx, bool)> = vec![];
    for c in &doc.components {
        let Some(pl) = &c.pcb else { continue };
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        let Some(fp) = footprint_for(part, &c.footprint) else { continue };
        let h = if pl.rot % 2 == 1 { pt(fp.court.y, fp.court.x) } else { fp.court };
        courts.push((c.id, Bx::around(pl.pos, h), pl.bottom));
    }
    for i in 0..courts.len() {
        for j in i + 1..courts.len() {
            if courts[i].2 == courts[j].2 && courts[i].1.overlaps(&courts[j].1) {
                let (a, bn) = (des.get(&courts[i].0).cloned().unwrap_or_default(), des.get(&courts[j].0).cloned().unwrap_or_default());
                let mut iss = issue(Severity::Warning, "DRC-OVERLAP", format!("{} and {} overlap", a, bn), "The space each part needs (its courtyard) overlaps another part, so they may physically collide during assembly.", "Move one of them apart.", Where::Board, courts[i].1.center() * 0.5 + courts[j].1.center() * 0.5);
                iss.items = vec![Sel::Comp(courts[i].0), Sel::Comp(courts[j].0)];
                out.push(iss);
            }
        }
    }
    // Unplaced and unrouted.
    let unplaced: Vec<&Component> = doc.components.iter().filter(|c| c.pcb.is_none() && lib.get(&doc.custom_parts, &c.part).map(|p| !p.power_port && p.footprint.is_some()).unwrap_or(false)).collect();
    if !unplaced.is_empty() {
        let mut i = issue(Severity::Warning, "DRC-UNPLACED", format!("{} part(s) from the schematic are not on the board yet", unplaced.len()), "The board must contain every part of the schematic.", "Use 'Update board from schematic'.", Where::Board, pt(0.0, 0.0));
        i.action = Some(("Update board".into(), Fix::PlaceOnBoard));
        out.push(i);
    }
    let mut per_net: HashMap<&str, (usize, Pt)> = HashMap::new();
    for (a, bb, n) in &cu.ratsnest {
        let e = per_net.entry(n.as_str()).or_insert((0, (*a + *bb) * 0.5));
        e.0 += 1;
    }
    let mut keys: Vec<_> = per_net.into_iter().collect();
    keys.sort_by(|a, b| natural_cmp(a.0, b.0));
    for (n, (cnt, p)) in keys {
        out.push(issue(Severity::Warning, "DRC-UNROUTED", format!("Net {} has {} unrouted connection(s)", n, cnt), "The thin ratsnest lines show connections the schematic asks for but no copper makes yet.", "Use the Track tool (press T... or click a pad) to draw copper between the pads.", Where::Board, p));
    }
    // Length matching (pro): net classes with a target length.
    for cl in &r.classes {
        if cl.target_length <= 0.0 {
            continue;
        }
        for net in &info.nets {
            if !cl.matches(&net.name) {
                continue;
            }
            let l = cu.net_lengths.get(&net.name).copied().unwrap_or(0.0);
            if l > 0.0 && (l - cl.target_length).abs() > cl.length_tolerance.max(0.01) {
                out.push(issue(Severity::Warning, "DRC-LENGTH", format!("{} is {:.2} mm long; target {:.2} ± {:.2} mm", net.name, l, cl.target_length, cl.length_tolerance), "Signals in a length-matched group must arrive at the same time, so their traces must have the same length.", "Lengthen or shorten the route (add a meander) until it is within tolerance.", Where::Board, pt(0.0, 0.0)));
            }
        }
    }
    out
}

/// Placement assistant: suggestions that never change anything unless accepted.
pub fn placement_tips(doc: &Document, lib: &Library, info: &NetInfo, cu: &Copper) -> Vec<Issue> {
    let mut out = vec![];
    for c in &doc.components {
        let (Some(pl), true) = (&c.pcb, c.part.starts_with("cap-0")) else { continue };
        // Find the IC power pad this cap shares a non-ground net with.
        let nets: Vec<String> = info.pin_net.iter().filter(|((cid, _), _)| *cid == c.id).map(|(_, n)| n.clone()).filter(|n| n != "GND").collect();
        for n in nets {
            let target = cu.pads.iter().find(|p| p.net == n && doc.comp(p.comp).map(|o| o.designator.starts_with('U')).unwrap_or(false) && lib.get(&doc.custom_parts, &doc.comp(p.comp).unwrap().part).is_some());
            if let Some(tp) = target {
                let d = tp.pos.dist(pl.pos);
                if d > 8.0 {
                    let ic = doc.comp(tp.comp).map(|o| o.designator.clone()).unwrap_or_default();
                    let dir = if tp.pos.x < pl.pos.x { -1.0 } else { 1.0 };
                    let goal = (tp.pos + pt(dir * -3.0, 3.0)).snap(0.5);
                    let mut i = issue(Severity::Tip, "ASSIST-PLACE", format!("Move {} closer to {} ({:.0} mm away)", c.designator, ic, d), "A decoupling capacitor works best within a few millimetres of the pin it protects; long tracks add inductance that defeats it.", "Accept the suggestion to move it next to the power pin.", Where::Board, pl.pos);
                    i.items.push(Sel::Comp(c.id));
                    i.action = Some(("Move it there".into(), Fix::MoveNear(c.id, goal)));
                    out.push(i);
                }
            }
        }
    }
    out
}

pub struct ReadyItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    pub fix: String,
}

pub fn readiness(doc: &Document, lib: &Library, erc: &[Issue], drc: &[Issue], cu: &Copper) -> Vec<ReadyItem> {
    let fab = fab_profiles().get(doc.fab_profile).cloned().unwrap_or_else(|| fab_profiles()[0].clone());
    let r = &doc.rules;
    let b = &doc.board;
    let bb = b.outline_box();
    let min_track = b.tracks.iter().map(|t| t.width).fold(f32::MAX, f32::min);
    let min_drill = b.vias.iter().map(|v| v.drill).chain(cu.pads.iter().filter(|p| p.drill > 0.0).map(|p| p.drill)).fold(f32::MAX, f32::min);
    let erc_err = erc.iter().filter(|i| i.sev == Severity::Error).count();
    let drc_err = drc.iter().filter(|i| i.sev == Severity::Error).count();
    let bom_parts: Vec<&Component> = doc.components.iter().filter(|c| lib.get(&doc.custom_parts, &c.part).map(|p| p.mount != Mount::Virtual).unwrap_or(false)).collect();
    let no_mpn = bom_parts.iter().filter(|c| lib.get(&doc.custom_parts, &c.part).map(|p| p.mpn.is_empty()).unwrap_or(true) && c.fields.get("MPN").map(|s| s.is_empty()).unwrap_or(true)).count();
    let placed = bom_parts.iter().filter(|c| c.pcb.is_some()).count();
    vec![
        ReadyItem { name: "Board outline".into(), ok: b.outline.len() >= 3, detail: if b.outline.len() >= 3 { format!("{:.1} × {:.1} mm", bb.w(), bb.h()) } else { "missing".into() }, fix: "Draw the board shape with the Board outline tool.".into() },
        ReadyItem { name: "Board fits the factory".into(), ok: bb.w() <= fab.max_w && bb.h() <= fab.max_h && b.copper_layers <= fab.max_layers, detail: format!("{} layers, max {} for '{}'", b.copper_layers, fab.max_layers, fab.name), fix: "Pick another fabrication profile or reduce layers/size.".into() },
        ReadyItem { name: "Schematic check (ERC)".into(), ok: erc_err == 0, detail: format!("{} error(s)", erc_err), fix: "Open the Issues panel and fix the schematic errors.".into() },
        ReadyItem { name: "Board check (DRC)".into(), ok: drc_err == 0, detail: format!("{} error(s)", drc_err), fix: "Open the Issues panel and fix the board errors.".into() },
        ReadyItem { name: "All parts on the board".into(), ok: placed == bom_parts.len(), detail: format!("{} of {} placed", placed, bom_parts.len()), fix: "Use 'Update board from schematic' and drag parts inside the outline.".into() },
        ReadyItem { name: "All connections routed".into(), ok: cu.unrouted == 0, detail: format!("{} of {} nets complete", cu.routed_nets, cu.total_nets), fix: "Draw tracks for every ratsnest line.".into() },
        ReadyItem { name: "Tracks within factory limit".into(), ok: min_track == f32::MAX || min_track + 1e-4 >= fab.min_track.max(0.0), detail: if min_track == f32::MAX { "no tracks".into() } else { format!("thinnest {:.3} mm, factory min {:.3} mm", min_track, fab.min_track) }, fix: "Widen tracks below the factory minimum.".into() },
        ReadyItem { name: "Spacing within factory limit".into(), ok: r.clearance + 1e-4 >= fab.min_space, detail: format!("rule {:.3} mm, factory min {:.3} mm", r.clearance, fab.min_space), fix: "Raise the clearance rule in Design rules.".into() },
        ReadyItem { name: "Drills within factory limit".into(), ok: min_drill == f32::MAX || min_drill + 1e-4 >= fab.min_drill, detail: if min_drill == f32::MAX { "no holes".into() } else { format!("smallest {:.2} mm, factory min {:.2} mm", min_drill, fab.min_drill) }, fix: "Enlarge via holes.".into() },
        ReadyItem { name: "Parts have order numbers".into(), ok: no_mpn == 0, detail: format!("{} part(s) without a manufacturer part number", no_mpn), fix: "Fill in MPN for each part in the inspector so assembly can buy them.".into() },
    ]
}
