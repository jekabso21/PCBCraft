//! Connectivity: schematic netlist extraction and PCB copper connectivity / ratsnest.

use super::geom::*;
use super::library::*;
use super::model::*;
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Dsu {
    p: Vec<usize>,
}
impl Dsu {
    pub fn new(n: usize) -> Dsu {
        Dsu { p: (0..n).collect() }
    }
    pub fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.p[r] != r {
            r = self.p[r];
        }
        let mut c = x;
        while self.p[c] != r {
            let n = self.p[c];
            self.p[c] = r;
            c = n;
        }
        r
    }
    pub fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.p[ra.max(rb)] = ra.min(rb);
        }
    }
    pub fn push(&mut self) -> usize {
        self.p.push(self.p.len());
        self.p.len() - 1
    }
}

/// World position of a schematic pin.
pub fn sch_pin_pos(c: &Component, p: &SymPin) -> Pt {
    let local = if c.mirror { p.pos.mirror_x() } else { p.pos };
    c.pos + local.rot(c.rot)
}

/// World direction of a pin (0 right,1 up,2 left,3 down).
pub fn sch_pin_dir(c: &Component, p: &SymPin) -> u8 {
    let d = if c.mirror { match p.dir { 0 => 2, 2 => 0, x => x } } else { p.dir };
    (d + c.rot) % 4
}

#[derive(Clone, Debug)]
pub struct Net {
    pub name: String,
    pub pins: Vec<(Id, String)>,
    pub named: bool,
}

#[derive(Default, Clone)]
pub struct NetInfo {
    pub nets: Vec<Net>,
    pub pin_net: HashMap<(Id, String), String>,
    pub wire_net: HashMap<Id, String>,
    pub label_net: HashMap<Id, String>,
    pub unconnected_pins: Vec<(Id, String, Pt, Id)>,
    pub junctions: Vec<(Id, Pt)>,
    pub lonely_labels: Vec<(Id, Id)>,
    pub lonely_power: Vec<Id>,
    pub noconnect_on_pin: HashSet<Id>,
    pub dangling_wire_ends: Vec<(Id, Pt)>,
}

#[derive(Clone)]
enum Owner {
    Pin(Id, String, bool),
    WireEnd(Id),
    Label(Id, String),
    NoConn(Id),
}

pub fn extract(doc: &Document, lib: &Library) -> NetInfo {
    let mut info = NetInfo::default();
    let mut dsu = Dsu::new(0);
    let mut node_of: HashMap<(Id, (i32, i32)), usize> = HashMap::new();
    let mut owners: Vec<(usize, Owner, Pt, Id)> = vec![];
    let mut label_names: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut node_pins: HashMap<usize, Vec<(Id, String)>> = HashMap::new();

    let mut node = |dsu: &mut Dsu, sheet: Id, p: Pt| -> usize {
        *node_of.entry((sheet, p.key())).or_insert_with(|| dsu.push())
    };

    for sh in &doc.sheets {
        let mut sheet_pts: Vec<(Pt, usize)> = vec![];
        let mut wires: Vec<(Pt, Pt, usize)> = vec![];
        let mut degree: HashMap<(i32, i32), (u32, Pt)> = HashMap::new();
        for w in &sh.wires {
            let na = node(&mut dsu, sh.id, w.a);
            let nb = node(&mut dsu, sh.id, w.b);
            dsu.union(na, nb);
            wires.push((w.a, w.b, na));
            owners.push((na, Owner::WireEnd(w.id), w.a, sh.id));
            owners.push((nb, Owner::WireEnd(w.id), w.b, sh.id));
            sheet_pts.push((w.a, na));
            sheet_pts.push((w.b, nb));
            degree.entry(w.a.key()).or_insert((0, w.a)).0 += 1;
            degree.entry(w.b.key()).or_insert((0, w.b)).0 += 1;
        }
        for c in doc.components.iter().filter(|c| c.sheet == sh.id) {
            let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
            for p in &part.symbol.pins {
                let pos = sch_pin_pos(c, p);
                let n = node(&mut dsu, sh.id, pos);
                // Extra units of a multi-unit part: their pins belong to the owning component.
                owners.push((n, Owner::Pin(c.owner(), p.num.clone(), part.power_port), pos, sh.id));
                sheet_pts.push((pos, n));
                if let Some(e) = degree.get_mut(&pos.key()) {
                    e.0 += 1;
                }
                if part.power_port {
                    label_names.entry(c.value.clone()).or_default().push(n);
                }
            }
        }
        for l in &sh.labels {
            let n = node(&mut dsu, sh.id, l.pos);
            owners.push((n, Owner::Label(l.id, l.name.clone()), l.pos, sh.id));
            sheet_pts.push((l.pos, n));
            label_names.entry(l.name.clone()).or_default().push(n);
        }
        for nc in &sh.noconnects {
            let n = node(&mut dsu, sh.id, nc.pos);
            owners.push((n, Owner::NoConn(nc.id), nc.pos, sh.id));
        }
        // T-junctions: a point lying on the interior of a wire joins it.
        for (p, n) in &sheet_pts {
            for (a, b, wn) in &wires {
                if p.near(*a, 0.01) || p.near(*b, 0.01) {
                    continue;
                }
                if dist_pt_seg(*p, *a, *b) < 0.01 {
                    dsu.union(*n, *wn);
                    if let Some(e) = degree.get_mut(&p.key()) {
                        e.0 += 2;
                    }
                }
            }
        }
        for (_, (d, p)) in degree {
            if d >= 3 {
                info.junctions.push((sh.id, p));
            }
        }
    }
    for (_, ns) in &label_names {
        for w in ns.windows(2) {
            dsu.union(w[0], w[1]);
        }
    }

    // Gather by root.
    let mut root_items: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, (n, _, _, _)) in owners.iter().enumerate() {
        let r = dsu.find(*n);
        root_items.entry(r).or_default().push(i);
    }
    let des_of: HashMap<Id, String> = doc.components.iter().map(|c| (c.id, c.designator.clone())).collect();
    let mut root_name: HashMap<usize, (String, bool)> = HashMap::new();
    for (root, items) in &root_items {
        let mut power: Option<String> = None;
        let mut label: Option<String> = None;
        let mut pins: Vec<(String, String)> = vec![];
        for &i in items {
            match &owners[i].1 {
                Owner::Pin(cid, num, pwr) => {
                    if *pwr {
                        if let Some(c) = doc.comp(*cid) {
                            power.get_or_insert(c.value.clone());
                        }
                    } else {
                        pins.push((des_of.get(cid).cloned().unwrap_or_default(), num.clone()));
                    }
                }
                Owner::Label(_, n) => {
                    if label.as_ref().map(|l| n < l).unwrap_or(true) {
                        label = Some(n.clone());
                    }
                }
                _ => {}
            }
        }
        pins.sort_by(|a, b| natural_cmp(&a.0, &b.0).then(natural_cmp(&a.1, &b.1)));
        let (name, named) = if let Some(p) = power {
            (p, true)
        } else if let Some(l) = label {
            (l, true)
        } else if let Some((d, n)) = pins.first() {
            (format!("Net-{}-{}", d, n), false)
        } else {
            (format!("Net-{}", root), false)
        };
        root_name.insert(*root, (name, named));
    }

    let mut nets: BTreeMap<String, Net> = BTreeMap::new();
    for (root, items) in &root_items {
        let (name, named) = root_name[root].clone();
        let real_pins: Vec<usize> = items.iter().copied().filter(|&i| matches!(owners[i].1, Owner::Pin(_, _, false))).collect();
        let has_wire = items.iter().any(|&i| matches!(owners[i].1, Owner::WireEnd(_)));
        let has_label = items.iter().any(|&i| matches!(owners[i].1, Owner::Label(..)));
        let nc_ids: Vec<Id> = items.iter().filter_map(|&i| if let Owner::NoConn(id) = owners[i].1 { Some(id) } else { None }).collect();
        let power_ids: Vec<Id> = items.iter().filter_map(|&i| if let Owner::Pin(cid, _, true) = owners[i].1 { Some(cid) } else { None }).collect();
        for &i in items {
            match &owners[i].1 {
                Owner::WireEnd(w) => {
                    info.wire_net.insert(*w, name.clone());
                }
                Owner::Label(l, _) => {
                    info.label_net.insert(*l, name.clone());
                    if real_pins.is_empty() && !has_wire {
                        info.lonely_labels.push((owners[i].3, *l));
                    }
                }
                _ => {}
            }
        }
        if real_pins.is_empty() && !has_wire && !has_label {
            for id in &power_ids {
                info.lonely_power.push(*id);
            }
        }
        // A pin alone at its node (nothing else attached) is unconnected.
        if real_pins.len() == 1 && !has_wire && !has_label && power_ids.is_empty() {
            let i = real_pins[0];
            if let Owner::Pin(cid, num, _) = &owners[i].1 {
                if !nc_ids.is_empty() {
                    for id in nc_ids {
                        info.noconnect_on_pin.insert(id);
                    }
                } else {
                    info.unconnected_pins.push((*cid, num.clone(), owners[i].2, owners[i].3));
                }
            }
            continue;
        }
        if !nc_ids.is_empty() && real_pins.len() == 1 {
            for id in &nc_ids {
                info.noconnect_on_pin.insert(*id);
            }
        }
        if real_pins.is_empty() && power_ids.is_empty() {
            continue;
        }
        let e = nets.entry(name.clone()).or_insert(Net { name: name.clone(), pins: vec![], named });
        for &i in &real_pins {
            if let Owner::Pin(cid, num, _) = &owners[i].1 {
                if !e.pins.contains(&(*cid, num.clone())) {
                    e.pins.push((*cid, num.clone()));
                }
                info.pin_net.insert((*cid, num.clone()), name.clone());
            }
        }
    }
    // Dangling wire ends: wire end touching nothing but that wire.
    for sh in &doc.sheets {
        let mut cnt: HashMap<(i32, i32), u32> = HashMap::new();
        for w in &sh.wires {
            *cnt.entry(w.a.key()).or_default() += 1;
            *cnt.entry(w.b.key()).or_default() += 1;
        }
        let mut others: HashSet<(i32, i32)> = HashSet::new();
        for c in doc.components.iter().filter(|c| c.sheet == sh.id) {
            if let Some(part) = lib.get(&doc.custom_parts, &c.part) {
                for p in &part.symbol.pins {
                    others.insert(sch_pin_pos(c, p).key());
                }
            }
        }
        for l in &sh.labels {
            others.insert(l.pos.key());
        }
        for nc in &sh.noconnects {
            others.insert(nc.pos.key());
        }
        for w in &sh.wires {
            for e in [w.a, w.b] {
                if cnt[&e.key()] == 1 && !others.contains(&e.key()) {
                    let on_other = sh.wires.iter().any(|o| o.id != w.id && dist_pt_seg(e, o.a, o.b) < 0.01);
                    if !on_other {
                        info.dangling_wire_ends.push((sh.id, e));
                    }
                }
            }
        }
    }
    info.nets = nets.into_values().filter(|n| n.pins.len() >= 1).collect();
    info.nets.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    info
}

pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| -> (String, i64, String) {
        let pre: String = s.chars().take_while(|c| !c.is_ascii_digit()).collect();
        let rest = &s[pre.len()..];
        let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let tail = rest[num.len()..].to_string();
        (pre, num.parse().unwrap_or(-1), tail)
    };
    let (pa, na, ta) = split(a);
    let (pb, nb, tb) = split(b);
    pa.cmp(&pb).then(na.cmp(&nb)).then(ta.cmp(&tb))
}

// ---------------------------------------------------------------- PCB side

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PadSide {
    Top,
    Bottom,
    All,
}

#[derive(Clone, Debug)]
pub struct PadInst {
    pub comp: Id,
    pub num: String,
    pub pos: Pt,
    pub size: Pt,
    pub shape: PadShape,
    pub drill: f32,
    pub side: PadSide,
    pub net: String,
    /// Rotation beyond quarter turns, degrees counter-clockwise on screen (0 for most pads).
    pub angle: f32,
    /// Corner radius of a rectangular pad in mm (0 = sharp corners).
    pub corner: f32,
}

impl PadInst {
    pub fn on(&self, l: Layer) -> bool {
        match self.side {
            PadSide::All => l.is_copper(),
            PadSide::Top => l == Layer::TopCu,
            PadSide::Bottom => l == Layer::BotCu,
        }
    }
    pub fn rotated(&self) -> bool {
        self.angle.abs() > 0.01 && self.shape != PadShape::Round
    }
    /// Unit vector of the pad's own x axis on the board.
    fn axis(&self) -> Pt {
        let a = self.angle.to_radians();
        pt(a.cos(), -a.sin())
    }
    pub fn bx(&self) -> Bx {
        if self.rotated() {
            let (u, h) = (self.axis(), self.size * 0.5);
            let ext = pt(h.x * u.x.abs() + h.y * u.y.abs(), h.x * u.y.abs() + h.y * u.x.abs());
            return Bx::around(self.pos, ext);
        }
        Bx::around(self.pos, self.size * 0.5)
    }
    /// The pad's copper outline as a polygon (grown by `grow` on every side).
    pub fn outline(&self, grow: f32) -> Vec<Pt> {
        let (u, h) = (self.axis(), self.size * 0.5 + pt(grow, grow));
        let v = pt(-u.y, u.x);
        match self.shape {
            PadShape::Rect if self.corner > 0.0 => {
                // Rounded rectangle: a quarter circle at each corner.
                let r = self.corner + grow;
                let inner = h - pt(r, r);
                let mut pts = vec![];
                for (k, (sx, sy)) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].iter().enumerate() {
                    let c = self.pos + u * (sx * inner.x) + v * (sy * inner.y);
                    for s in 0..=4 {
                        let a = (k as f32 + s as f32 / 4.0) * std::f32::consts::FRAC_PI_2;
                        pts.push(c + u * (r * a.cos()) + v * (r * a.sin()));
                    }
                }
                pts
            }
            PadShape::Rect => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(sx, sy)| self.pos + u * (sx * h.x) + v * (sy * h.y)).collect(),
            _ => {
                // Capsule (round ends on the long side).
                let r = h.x.min(h.y);
                let (along, l) = if h.x >= h.y { (u, h.x - r) } else { (v, h.y - r) };
                let side = pt(-along.y, along.x);
                let mut pts = vec![];
                for (c, s) in [(self.pos + along * l, 1.0f32), (self.pos - along * l, -1.0)] {
                    for k in 0..=8 {
                        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 8.0;
                        pts.push(c + along * (s * r * a.cos()) + side * (s * r * a.sin()));
                    }
                }
                pts
            }
        }
    }
    /// Copper shape as either a box or a capsule (segment + radius).
    pub fn shape_geom(&self) -> Shape {
        if self.rotated() {
            // A rotated rectangle is checked as the capsule inside it.
            let (u, h) = (self.axis(), self.size * 0.5);
            let v = pt(-u.y, u.x);
            let r = h.x.min(h.y);
            let (along, l) = if h.x >= h.y { (u, h.x - r) } else { (v, h.y - r) };
            return Shape::Cap(self.pos - along * l, self.pos + along * l, r);
        }
        match self.shape {
            PadShape::Rect if self.corner > 0.0 => Shape::RBox(self.bx().grow(-self.corner), self.corner),
            PadShape::Rect => Shape::Box(self.bx()),
            PadShape::Round => Shape::Cap(self.pos, self.pos, self.size.x.min(self.size.y) / 2.0),
            PadShape::Oval => {
                let r = self.size.x.min(self.size.y) / 2.0;
                let h = self.size * 0.5 - pt(r, r);
                Shape::Cap(self.pos - h, self.pos + h, r)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Box(Bx),
    Cap(Pt, Pt, f32),
    /// A rounded rectangle: the inner box grown by a radius on every side.
    RBox(Bx, f32),
}

/// Every shape is a core (a box or a segment) grown by a radius.
enum Core {
    B(Bx),
    S(Pt, Pt),
}

fn core(s: &Shape) -> (Core, f32) {
    match s {
        Shape::Box(b) => (Core::B(*b), 0.0),
        Shape::RBox(b, r) => (Core::B(*b), *r),
        Shape::Cap(a, b, r) => (Core::S(*a, *b), *r),
    }
}

pub fn shape_dist(a: &Shape, b: &Shape) -> f32 {
    let ((ca, ra), (cb, rb)) = (core(a), core(b));
    let d = match (&ca, &cb) {
        (Core::B(x), Core::B(y)) => dist_box_box(x, y),
        (Core::S(a1, a2), Core::B(bx)) | (Core::B(bx), Core::S(a1, a2)) => dist_seg_box(*a1, *a2, bx),
        (Core::S(a1, a2), Core::S(b1, b2)) => dist_seg_seg(*a1, *a2, *b1, *b2),
    };
    (d - ra - rb).max(0.0)
}

pub fn shape_bx(s: &Shape) -> Bx {
    match s {
        Shape::Box(b) => *b,
        Shape::RBox(b, r) => b.grow(*r),
        Shape::Cap(a, b, r) => Bx::new(*a, *b).grow(*r),
    }
}

/// World transform for a footprint-local point.
pub fn fp_xform(pl: &PcbPlace, p: Pt) -> Pt {
    let l = if pl.bottom { p.mirror_x() } else { p };
    pl.pos + l.rot(pl.rot)
}

pub fn pads(doc: &Document, lib: &Library, info: &NetInfo) -> Vec<PadInst> {
    let mut out = vec![];
    for c in &doc.components {
        let Some(pl) = &c.pcb else { continue };
        let Some(part) = lib.get(&doc.custom_parts, &c.part) else { continue };
        let Some(fp) = footprint_for(part, &c.footprint) else { continue };
        for p in &fp.pads {
            let size = if pl.rot % 2 == 1 { pt(p.size.y, p.size.x) } else { p.size };
            out.push(PadInst {
                comp: c.id,
                num: p.num.clone(),
                pos: fp_xform(pl, p.pos),
                size,
                shape: p.shape,
                drill: p.drill,
                side: if p.drill > 0.0 { PadSide::All } else if pl.bottom != p.back { PadSide::Bottom } else { PadSide::Top },
                net: info.pin_net.get(&(c.id, p.num.clone())).cloned().unwrap_or_default(),
                angle: if pl.bottom { -p.angle } else { p.angle },
                corner: if p.shape == PadShape::Rect { p.corner.clamp(0.0, 0.5) * p.size.x.min(p.size.y) } else { 0.0 },
            });
        }
    }
    out
}

pub struct Copper {
    pub pads: Vec<PadInst>,
    /// For each pad, track and via: its connectivity cluster.
    pub pad_cluster: Vec<usize>,
    pub ratsnest: Vec<(Pt, Pt, String)>,
    pub unrouted: usize,
    pub net_lengths: BTreeMap<String, f32>,
    pub routed_nets: usize,
    pub total_nets: usize,
}

pub fn copper(doc: &Document, lib: &Library, info: &NetInfo) -> Copper {
    let pads = pads(doc, lib, info);
    let b = &doc.board;
    let np = pads.len();
    let nt = b.tracks.len();
    let nv = b.vias.len();
    let npour = b.pours.len();
    let mut dsu = Dsu::new(np + nt + nv + npour);
    let ti = |i: usize| np + i;
    let vi = |i: usize| np + nt + i;
    let poi = |i: usize| np + nt + nv + i;
    for (i, t) in b.tracks.iter().enumerate() {
        let tb = Bx::new(t.a, t.b).grow(t.width);
        for (j, p) in pads.iter().enumerate() {
            if !p.on(t.layer) || !tb.overlaps(&p.bx()) {
                continue;
            }
            let pb = p.bx().grow(t.width * 0.25);
            if pb.contains(t.a) || pb.contains(t.b) || shape_dist(&p.shape_geom(), &Shape::Cap(t.a, t.b, t.width / 2.0)) <= 0.0 && p.net == t.net {
                dsu.union(j, ti(i));
            }
        }
        for (k, o) in b.tracks.iter().enumerate().skip(i + 1) {
            if o.layer != t.layer {
                continue;
            }
            let tol = t.width.max(o.width) * 0.5;
            if dist_pt_seg(t.a, o.a, o.b) <= tol || dist_pt_seg(t.b, o.a, o.b) <= tol || dist_pt_seg(o.a, t.a, t.b) <= tol || dist_pt_seg(o.b, t.a, t.b) <= tol {
                dsu.union(ti(i), ti(k));
            }
        }
        for (k, v) in b.vias.iter().enumerate() {
            if dist_pt_seg(v.pos, t.a, t.b) <= v.dia / 2.0 {
                dsu.union(ti(i), vi(k));
            }
        }
    }
    for (k, v) in b.vias.iter().enumerate() {
        for (j, p) in pads.iter().enumerate() {
            if p.bx().grow(v.dia / 2.0).contains(v.pos) {
                dsu.union(j, vi(k));
            }
        }
    }
    for (k, po) in b.pours.iter().enumerate() {
        if po.net.is_empty() {
            continue;
        }
        for (j, p) in pads.iter().enumerate() {
            if p.net == po.net && p.on(po.layer) && point_in_poly(p.pos, &po.poly) {
                dsu.union(j, poi(k));
            }
        }
        for (i, v) in b.vias.iter().enumerate() {
            if v.net == po.net && point_in_poly(v.pos, &po.poly) {
                dsu.union(vi(i), poi(k));
            }
        }
        for (i, t) in b.tracks.iter().enumerate() {
            if t.net == po.net && t.layer == po.layer && (point_in_poly(t.a, &po.poly) || point_in_poly(t.b, &po.poly)) {
                dsu.union(ti(i), poi(k));
            }
        }
    }
    let pad_cluster: Vec<usize> = (0..np + nt + nv).map(|i| dsu.find(i)).collect();

    // Ratsnest: per net, Prim's MST over pads where same-cluster edges are free.
    let mut by_net: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in pads.iter().enumerate() {
        if !p.net.is_empty() {
            by_net.entry(&p.net).or_default().push(i);
        }
    }
    let mut rats = vec![];
    let mut unrouted = 0;
    let mut routed_nets = 0;
    let total_nets = by_net.values().filter(|v| v.len() >= 2).count();
    for (net, idx) in &by_net {
        if idx.len() < 2 {
            continue;
        }
        let n = idx.len();
        let mut in_tree = vec![false; n];
        let mut best = vec![(f32::MAX, 0usize); n];
        in_tree[0] = true;
        for j in 1..n {
            best[j] = (cost(&pads, &pad_cluster, idx[0], idx[j]), 0);
        }
        let mut missing = 0;
        for _ in 1..n {
            let mut bi = usize::MAX;
            let mut bc = f32::MAX;
            for j in 0..n {
                if !in_tree[j] && best[j].0 < bc {
                    bc = best[j].0;
                    bi = j;
                }
            }
            if bi == usize::MAX {
                break;
            }
            in_tree[bi] = true;
            if bc > 0.0 {
                missing += 1;
                rats.push((pads[idx[best[bi].1]].pos, pads[idx[bi]].pos, net.to_string()));
            }
            for j in 0..n {
                if !in_tree[j] {
                    let c = cost(&pads, &pad_cluster, idx[bi], idx[j]);
                    if c < best[j].0 {
                        best[j] = (c, bi);
                    }
                }
            }
        }
        unrouted += missing;
        if missing == 0 {
            routed_nets += 1;
        }
    }
    let mut net_lengths = BTreeMap::new();
    for t in &b.tracks {
        *net_lengths.entry(t.net.clone()).or_insert(0.0) += t.a.dist(t.b);
    }
    Copper { pads, pad_cluster, ratsnest: rats, unrouted, net_lengths, routed_nets, total_nets }
}

fn cost(pads: &[PadInst], cl: &[usize], a: usize, b: usize) -> f32 {
    if cl[a] == cl[b] {
        0.0
    } else {
        pads[a].pos.dist(pads[b].pos).max(1e-3)
    }
}
