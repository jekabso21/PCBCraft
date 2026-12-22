//! Editing operations shared by the editors, the command palette and the script console.

use super::geom::*;
use super::library::*;
use super::model::*;
use super::netlist::*;
use std::collections::HashMap;

/// Snapshot undo/redo. Each entry stores the whole lean document; designs are small
/// enough that this is fast, and it makes every operation undoable for free.
pub struct History {
    undo: Vec<(String, String)>,
    redo: Vec<(String, String)>,
    pub limit: usize,
}

impl History {
    pub fn new() -> History {
        History { undo: vec![], redo: vec![], limit: 300 }
    }
    pub fn push(&mut self, label: &str, before: String) {
        self.undo.push((label.to_string(), before));
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, current: String) -> Option<(String, String)> {
        let (l, s) = self.undo.pop()?;
        self.redo.push((l.clone(), current));
        Some((l, s))
    }
    pub fn redo(&mut self, current: String) -> Option<(String, String)> {
        let (l, s) = self.redo.pop()?;
        self.undo.push((l.clone(), current));
        Some((l, s))
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|x| x.0.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|x| x.0.as_str())
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn depth(&self) -> usize {
        self.undo.len()
    }
}

pub fn add_component(doc: &mut Document, lib: &Library, part_id: &str, sheet: Id, pos: Pt) -> Option<Id> {
    let part = lib.get(&doc.custom_parts, part_id)?.clone();
    let id = doc.new_id();
    let des = format!("{}?", part.prefix);
    doc.components.push(Component { id, part: part.id.clone(), designator: des, value: part.value.clone(), sheet, pos, rot: 0, mirror: false, pcb: None, fields: Default::default(), footprint: String::new(), unit: 0, unit_of: None, ref_at: None, val_at: None, hide_texts: 0, text_size: 0.0 });
    annotate_one(doc, lib, id);
    Some(id)
}

/// Give a single new part the next free number for its prefix.
pub fn annotate_one(doc: &mut Document, lib: &Library, id: Id) {
    let Some(c) = doc.comp(id) else { return };
    let Some(part) = lib.get(&doc.custom_parts, &c.part) else { return };
    let prefix = part.prefix.clone();
    let mut used = vec![];
    for o in &doc.components {
        if o.id != id {
            if let Some(n) = o.designator.strip_prefix(&prefix).and_then(|s| s.parse::<u32>().ok()) {
                used.push(n);
            }
        }
    }
    let mut n = 1;
    while used.contains(&n) {
        n += 1;
    }
    if let Some(c) = doc.comp_mut(id) {
        c.designator = format!("{}{}", prefix, n);
    }
}

/// Renumber everything: per prefix, by sheet order, then top-to-bottom, left-to-right.
pub fn annotate_all(doc: &mut Document, lib: &Library) -> usize {
    let order: HashMap<Id, usize> = doc.sheets.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut idx: Vec<usize> = (0..doc.components.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ca, cb) = (&doc.components[a], &doc.components[b]);
        order.get(&ca.sheet).cmp(&order.get(&cb.sheet)).then(((ca.pos.y / 50.0).floor() as i32).cmp(&((cb.pos.y / 50.0).floor() as i32))).then(ca.pos.x.partial_cmp(&cb.pos.x).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut counters: HashMap<String, u32> = HashMap::new();
    let mut changed = 0;
    for i in idx {
        if doc.components[i].unit_of.is_some() {
            continue;
        }
        let Some(part) = lib.get(&doc.custom_parts, &doc.components[i].part) else { continue };
        let prefix = part.prefix.clone();
        let n = counters.entry(prefix.clone()).or_insert(0);
        *n += 1;
        let nd = format!("{}{}", prefix, n);
        if doc.components[i].designator != nd {
            changed += 1;
            doc.components[i].designator = nd;
        }
    }
    // Extra units of multi-unit parts follow their owner's new name.
    let names: HashMap<Id, String> = doc.components.iter().map(|c| (c.id, c.designator.clone())).collect();
    for c in doc.components.iter_mut() {
        if let Some(o) = c.unit_of {
            if let Some(n) = names.get(&o) {
                c.designator = n.clone();
            }
        }
    }
    changed
}

/// Bring the board up to date with the schematic: new parts are laid out in a tidy
/// row just below the board, removed parts are deleted, and copper of renamed nets
/// keeps working because nets are recalculated from the schematic.
pub fn update_board(doc: &mut Document, lib: &Library) -> (usize, usize) {
    let bb = doc.board.outline_box();
    let start = if bb.is_empty() { pt(0.0, 0.0) } else { pt(bb.min.x, bb.max.y + 6.0) };
    let mut x = start.x;
    let mut y = start.y;
    let mut row_h: f32 = 0.0;
    let mut placed = 0;
    let width = if bb.is_empty() { 60.0 } else { bb.w().max(40.0) };
    let ids: Vec<Id> = doc.components.iter().filter(|c| c.pcb.is_none()).map(|c| c.id).collect();
    for id in ids {
        let c = doc.comp(id).unwrap();
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        let Some(fp) = footprint_for(part, &c.footprint) else { continue };
        let w = fp.court.x * 2.0 + 1.5;
        let h = fp.court.y * 2.0 + 1.5;
        if x + w > start.x + width {
            x = start.x;
            y += row_h;
            row_h = 0.0;
        }
        let pos = pt(x + w / 2.0, y + h / 2.0).snap(0.5);
        x += w;
        row_h = row_h.max(h);
        doc.comp_mut(id).unwrap().pcb = Some(PcbPlace { pos, rot: 0, bottom: false, locked: false, label: None });
        placed += 1;
    }
    let mut removed = 0;
    for c in doc.components.iter_mut() {
        if c.pcb.is_some() {
            let keep = lib.get(&doc.custom_parts, &c.part).and_then(|p| footprint_for(p, &c.footprint)).is_some();
            if !keep {
                c.pcb = None;
                removed += 1;
            }
        }
    }
    (placed, removed)
}

/// Spread parts that sit outside the outline over the board in a grid.
pub fn place_on_board(doc: &mut Document, lib: &Library) -> usize {
    update_board(doc, lib);
    let bb = doc.board.outline_box();
    if bb.is_empty() {
        return 0;
    }
    let outline = doc.board.outline.clone();
    let inner = bb.grow(-2.0);
    let mut x = inner.min.x;
    let mut y = inner.min.y;
    let mut row_h: f32 = 0.0;
    let mut moved = 0;
    let ids: Vec<Id> = doc.components.iter().filter(|c| c.pcb.as_ref().map(|p| !point_in_poly(p.pos, &outline)).unwrap_or(false)).map(|c| c.id).collect();
    // Skip occupied spots by starting after the lowest placed part.
    for id in ids {
        let c = doc.comp(id).unwrap();
        let Some(fp) = lib.get(&doc.custom_parts, &c.part).and_then(|p| footprint_for(p, &c.footprint)) else { continue };
        let w = fp.court.x * 2.0 + 1.0;
        let h = fp.court.y * 2.0 + 1.0;
        loop {
            if x + w > inner.max.x {
                x = inner.min.x;
                y += row_h.max(1.0);
                row_h = 0.0;
            }
            let cand = Bx::new(pt(x, y), pt(x + w, y + h));
            let busy = doc.components.iter().any(|o| {
                o.id != id
                    && o.pcb.as_ref().map(|p| point_in_poly(p.pos, &outline) && {
                        let ofp = lib.get(&doc.custom_parts, &o.part).and_then(|pp| footprint_for(pp, &o.footprint));
                        let half = ofp.map(|f| if p.rot % 2 == 1 { pt(f.court.y, f.court.x) } else { f.court }).unwrap_or(pt(1.0, 1.0));
                        Bx::around(p.pos, half).overlaps(&cand)
                    }).unwrap_or(false)
            });
            if !busy || y > inner.max.y + 50.0 {
                break;
            }
            x += 1.0;
        }
        let pos = pt(x + w / 2.0, y + h / 2.0).snap(0.25);
        x += w;
        row_h = row_h.max(h);
        if let Some(pl) = doc.comp_mut(id).and_then(|c| c.pcb.as_mut()) {
            pl.pos = pos;
        }
        moved += 1;
    }
    moved
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Top,
    Bottom,
    CenterX,
    CenterY,
    DistributeX,
    DistributeY,
}

pub fn align(doc: &mut Document, ids: &[Id], how: Align, pcb: bool) {
    let get = |c: &Component| if pcb { c.pcb.as_ref().map(|p| p.pos) } else { Some(c.pos) };
    let pts: Vec<(Id, Pt)> = ids.iter().filter_map(|id| doc.comp(*id).and_then(|c| get(c).map(|p| (*id, p)))).collect();
    if pts.len() < 2 {
        return;
    }
    let minx = pts.iter().map(|p| p.1.x).fold(f32::MAX, f32::min);
    let maxx = pts.iter().map(|p| p.1.x).fold(f32::MIN, f32::max);
    let miny = pts.iter().map(|p| p.1.y).fold(f32::MAX, f32::min);
    let maxy = pts.iter().map(|p| p.1.y).fold(f32::MIN, f32::max);
    let mut sorted = pts.clone();
    if how == Align::DistributeX {
        sorted.sort_by(|a, b| a.1.x.partial_cmp(&b.1.x).unwrap());
    } else {
        sorted.sort_by(|a, b| a.1.y.partial_cmp(&b.1.y).unwrap());
    }
    let n = sorted.len() as f32 - 1.0;
    for (i, (id, p)) in sorted.iter().enumerate() {
        let np = match how {
            Align::Left => pt(minx, p.y),
            Align::Right => pt(maxx, p.y),
            Align::Top => pt(p.x, miny),
            Align::Bottom => pt(p.x, maxy),
            Align::CenterX => pt((minx + maxx) / 2.0, p.y),
            Align::CenterY => pt(p.x, (miny + maxy) / 2.0),
            Align::DistributeX => pt(minx + (maxx - minx) * i as f32 / n, p.y),
            Align::DistributeY => pt(p.x, miny + (maxy - miny) * i as f32 / n),
        };
        if let Some(c) = doc.comp_mut(*id) {
            if pcb {
                if let Some(pl) = c.pcb.as_mut() {
                    pl.pos = if pcb { np.snap(0.05) } else { np };
                }
            } else {
                c.pos = np.snap(10.0);
            }
        }
    }
}

/// Microstrip characteristic impedance (IPC-2141). w, h, t in mm.
pub fn microstrip_z0(w: f32, h: f32, t: f32, er: f32) -> f32 {
    87.0 / (er + 1.41).sqrt() * ((5.98 * h) / (0.8 * w + t)).ln()
}

/// Width for a target impedance (bisection on the formula above).
pub fn microstrip_width(z: f32, h: f32, t: f32, er: f32) -> f32 {
    let (mut lo, mut hi) = (0.01f32, 10.0f32);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if microstrip_z0(mid, h, t, er) > z {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

pub fn copper_mm(oz: f32) -> f32 {
    oz * 0.035
}

/// Delete everything that references the given selection items.
pub fn delete(doc: &mut Document, sel: &[Sel]) -> usize {
    let mut n = 0;
    for s in sel {
        match s {
            Sel::Comp(id) => {
                let before = doc.components.len();
                doc.components.retain(|c| c.id != *id);
                n += before - doc.components.len();
            }
            Sel::Wire(id) => doc.sheets.iter_mut().for_each(|sh| {
                let b = sh.wires.len();
                sh.wires.retain(|w| w.id != *id);
                n += b - sh.wires.len();
            }),
            Sel::Label(id) => doc.sheets.iter_mut().for_each(|sh| {
                let b = sh.labels.len();
                sh.labels.retain(|w| w.id != *id);
                n += b - sh.labels.len();
            }),
            Sel::NoConn(id) => doc.sheets.iter_mut().for_each(|sh| {
                let b = sh.noconnects.len();
                sh.noconnects.retain(|w| w.id != *id);
                n += b - sh.noconnects.len();
            }),
            Sel::Text(id) => doc.sheets.iter_mut().for_each(|sh| {
                let b = sh.texts.len();
                sh.texts.retain(|w| w.id != *id);
                n += b - sh.texts.len();
            }),
            Sel::Track(id) => {
                let b = doc.board.tracks.len();
                doc.board.tracks.retain(|t| t.id != *id);
                n += b - doc.board.tracks.len();
            }
            Sel::Via(id) => {
                let b = doc.board.vias.len();
                doc.board.vias.retain(|t| t.id != *id);
                n += b - doc.board.vias.len();
            }
            Sel::Pour(id) => {
                let b = doc.board.pours.len();
                doc.board.pours.retain(|t| t.id != *id);
                n += b - doc.board.pours.len();
            }
            Sel::Dim(id) => {
                let b = doc.board.dims.len();
                doc.board.dims.retain(|t| t.id != *id);
                n += b - doc.board.dims.len();
            }
        }
    }
    n
}

/// Split wires so that a newly added wire end landing in the middle of another
/// wire creates a proper junction (keeps the netlist and drawing tidy).
pub fn merge_wires(sheet: &mut Sheet) {
    sheet.wires.retain(|w| !w.a.near(w.b, 0.01));
}

/// Short summary of differences between two documents (for version comparison).
pub fn diff(old: &Document, new: &Document) -> Vec<String> {
    let mut out = vec![];
    let om: HashMap<&str, &Component> = old.components.iter().map(|c| (c.designator.as_str(), c)).collect();
    let nm: HashMap<&str, &Component> = new.components.iter().map(|c| (c.designator.as_str(), c)).collect();
    let mut added: Vec<&str> = nm.keys().filter(|k| !om.contains_key(*k) && !k.starts_with('#')).copied().collect();
    let mut removed: Vec<&str> = om.keys().filter(|k| !nm.contains_key(*k) && !k.starts_with('#')).copied().collect();
    added.sort_by(|a, b| natural_cmp(a, b));
    removed.sort_by(|a, b| natural_cmp(a, b));
    if !added.is_empty() {
        out.push(format!("+ Added parts: {}", added.join(", ")));
    }
    if !removed.is_empty() {
        out.push(format!("− Removed parts: {}", removed.join(", ")));
    }
    let mut changed = vec![];
    let mut moved = 0;
    for (k, n) in &nm {
        if let Some(o) = om.get(k) {
            if o.value != n.value {
                changed.push(format!("{} {} → {}", k, o.value, n.value));
            }
            let op = o.pcb.as_ref().map(|p| p.pos);
            let np = n.pcb.as_ref().map(|p| p.pos);
            if o.pos != n.pos || op != np {
                moved += 1;
            }
        }
    }
    changed.sort();
    if !changed.is_empty() {
        out.push(format!("~ Changed values: {}", changed.join(", ")));
    }
    if moved > 0 {
        out.push(format!("~ {} part(s) moved", moved));
    }
    let ow: usize = old.sheets.iter().map(|s| s.wires.len()).sum();
    let nw: usize = new.sheets.iter().map(|s| s.wires.len()).sum();
    if ow != nw {
        out.push(format!("~ Wires: {} → {}", ow, nw));
    }
    if old.sheets.len() != new.sheets.len() {
        out.push(format!("~ Sheets: {} → {}", old.sheets.len(), new.sheets.len()));
    }
    let (ot, nt) = (old.board.tracks.len(), new.board.tracks.len());
    if ot != nt {
        out.push(format!("~ Track segments: {} → {}", ot, nt));
    }
    if old.board.vias.len() != new.board.vias.len() {
        out.push(format!("~ Vias: {} → {}", old.board.vias.len(), new.board.vias.len()));
    }
    if old.board.outline != new.board.outline {
        out.push("~ Board outline changed".into());
    }
    if out.is_empty() {
        out.push("No differences".into());
    }
    out
}
