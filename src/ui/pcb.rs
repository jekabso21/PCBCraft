//! Board editor canvas: drawing and interaction.

use super::app::*;
use super::kit::*;
use crate::engine::checks::{Severity, Where};
use crate::engine::geom::*;
use crate::engine::library::footprint_for;
use crate::engine::model::*;
use crate::engine::netlist::{fp_xform, PadInst};
use macroquad::prelude::*;

pub fn layer_color(l: Layer, t: &Theme) -> Color {
    let _ = t;
    hex(match l {
        Layer::TopCu => 0xE8734A,
        Layer::BotCu => 0x4A90E2,
        Layer::In1 => 0xD4B14A,
        Layer::In2 => 0x48B88E,
        Layer::In3 => 0xB46FE0,
        Layer::In4 => 0xE06FA8,
        Layer::TopSilk => 0xF0F0E8,
        Layer::BotSilk => 0xA9B7C6,
        Layer::TopMask => 0x8E5FD0,
        Layer::BotMask => 0x5F8ED0,
        Layer::TopPaste => 0x9AA5B1,
        Layer::BotPaste => 0x6E7A86,
        Layer::Outline => 0xF2D04B,
        Layer::Doc => 0x7FD1E8,
    })
}

pub fn fill_poly_screen(pts: &[Vec2], c: Color) {
    let world: Vec<Pt> = pts.iter().map(|v| pt(v.x, v.y)).collect();
    for tri in triangulate(&world) {
        draw_triangle(pts[tri[0]], pts[tri[1]], pts[tri[2]], c);
    }
}

impl App {
    /// A placed pad, drawn at its own angle when it is rotated off the grid.
    pub fn draw_pad(&self, pad: &crate::engine::netlist::PadInst, grow: f32, c: Color) {
        if pad.rotated() || pad.corner > 0.0 {
            let pts: Vec<Vec2> = pad.outline(grow).iter().map(|p| self.w2s(*p)).collect();
            fill_poly_screen(&pts, c);
        } else {
            self.draw_pad_s(pad.pos, pad.size, pad.shape, grow, c);
        }
    }

    pub fn draw_pad_s(&self, pos: Pt, size: Pt, shape: PadShape, grow: f32, c: Color) {
        let z = self.pcb_cam.zoom;
        let q = self.w2s(pos);
        let (w, h) = ((size.x + 2.0 * grow) * z, (size.y + 2.0 * grow) * z);
        match shape {
            PadShape::Rect => draw_rectangle(q.x - w / 2.0, q.y - h / 2.0, w, h, c),
            PadShape::Round => draw_circle(q.x, q.y, w.min(h) / 2.0, c),
            PadShape::Oval => {
                let r = w.min(h) / 2.0;
                if w > h {
                    draw_rectangle(q.x - w / 2.0 + r, q.y - r, w - 2.0 * r, 2.0 * r, c);
                    draw_circle(q.x - w / 2.0 + r, q.y, r, c);
                    draw_circle(q.x + w / 2.0 - r, q.y, r, c);
                } else {
                    draw_rectangle(q.x - r, q.y - h / 2.0 + r, 2.0 * r, h - 2.0 * r, c);
                    draw_circle(q.x, q.y - h / 2.0 + r, r, c);
                    draw_circle(q.x, q.y + h / 2.0 - r, r, c);
                }
            }
        }
    }

    fn comp_court(&self, c: &Component) -> Option<Bx> {
        let pl = c.pcb.as_ref()?;
        let fp = footprint_for(self.part(&c.part)?, &c.footprint)?;
        let h = if pl.rot % 2 == 1 { pt(fp.court.y, fp.court.x) } else { fp.court };
        Some(Bx::around(pl.pos, h))
    }

    fn pcb_hit(&self, p: Pt) -> Option<Sel> {
        let z = self.pcb_cam.zoom;
        let tol = 4.0 / z;
        for v in self.doc.board.vias.iter().rev() {
            if v.pos.dist(p) < v.dia / 2.0 + tol {
                return Some(Sel::Via(v.id));
            }
        }
        let mut layers = vec![self.active_layer];
        layers.extend(self.doc.board.copper().into_iter().filter(|l| *l != self.active_layer));
        for l in &layers {
            if self.hidden.contains(l) {
                continue;
            }
            for t in self.doc.board.tracks.iter().rev().filter(|t| t.layer == *l) {
                if dist_pt_seg(p, t.a, t.b) < t.width / 2.0 + tol {
                    return Some(Sel::Track(t.id));
                }
            }
        }
        let bottom_first = self.active_layer == Layer::BotCu;
        let mut comps: Vec<&Component> = self.doc.components.iter().filter(|c| c.pcb.is_some()).collect();
        comps.sort_by_key(|c| (c.pcb.as_ref().unwrap().bottom != bottom_first) as u8);
        for c in comps {
            if let Some(b) = self.comp_court(c) {
                if b.contains(p) {
                    return Some(Sel::Comp(c.id));
                }
            }
        }
        for d in &self.doc.board.dims {
            if dist_pt_seg(p, d.a, d.b) < tol * 2.0 {
                return Some(Sel::Dim(d.id));
            }
        }
        for po in self.doc.board.pours.iter().rev() {
            if !self.hidden.contains(&po.layer) && point_in_poly(p, &po.poly) {
                return Some(Sel::Pour(po.id));
            }
        }
        None
    }

    /// Snap to pads / vias / track ends; returns the point and the net found there.
    fn pcb_snap(&self, p: Pt) -> (Pt, Option<String>, bool) {
        let z = self.pcb_cam.zoom;
        for pad in &self.d.cu().pads {
            if pad.bx().grow(2.0 / z).contains(p) && pad.on(self.route.as_ref().map(|r| r.layer).unwrap_or(self.active_layer)) {
                return (pad.pos, Some(pad.net.clone()), true);
            }
        }
        for v in &self.doc.board.vias {
            if v.pos.dist(p) < v.dia / 2.0 + 3.0 / z {
                return (v.pos, Some(v.net.clone()), true);
            }
        }
        for t in &self.doc.board.tracks {
            for e in [t.a, t.b] {
                if e.dist(p) < t.width / 2.0 + 4.0 / z {
                    return (e, Some(t.net.clone()), true);
                }
            }
        }
        (p.snap(self.s.pcb_grid), None, false)
    }

    fn net_at(&self, p: Pt) -> String {
        for pad in &self.d.cu().pads {
            if pad.bx().contains(p) {
                return pad.net.clone();
            }
        }
        for t in &self.doc.board.tracks {
            if dist_pt_seg(p, t.a, t.b) < t.width / 2.0 {
                return t.net.clone();
            }
        }
        for po in &self.doc.board.pours {
            if point_in_poly(p, &po.poly) {
                return po.net.clone();
            }
        }
        String::new()
    }

    fn pcb_input(&mut self) {
        let inp = self.ui.inp.clone();
        let inside = self.canvas.contains(inp.mouse) && self.ui.free() && !self.ctx_rect.contains(inp.mouse);
        let p = self.s2w(inp.mouse);
        if inside {
            self.cursor = p;
        }
        if let Some(Drag::Pan { mouse, center }) = self.drag.clone() {
            if inp.down[2] || (inp.down[0] && self.space_pan) {
                let d = (inp.mouse - mouse) / self.pcb_cam.zoom;
                self.pcb_cam.center = center - pt(d.x, d.y);
                return;
            } else {
                self.drag = None;
            }
        }
        self.space_pan = !self.ui.typing() && inp.keys_down.contains(&KeyCode::Space);
        if !inside {
            if self.drag.is_some() {
                self.update_drag_pcb(p);
                if !inp.down[0] {
                    self.end_drag_pcb(p, &inp);
                }
            }
            return;
        }
        if inp.wheel != 0.0 {
            self.zoom_at(if inp.wheel > 0.0 { 1.18 } else { 1.0 / 1.18 }, inp.mouse);
        }
        if inp.pressed[2] || (inp.pressed[0] && self.space_pan) {
            self.drag = Some(Drag::Pan { mouse: inp.mouse, center: self.pcb_cam.center });
            return;
        }
        if inp.pressed[1] {
            if self.route.is_some() {
                self.finish_route();
            } else if self.tool != Tool::Select {
                self.set_tool(Tool::Select);
            }
            return;
        }
        let g = self.s.pcb_grid;
        match self.tool {
            Tool::Select => {
                if inp.pressed[0] {
                    // Outline vertex handles first.
                    let z = self.pcb_cam.zoom;
                    if let Some(idx) = self.doc.board.outline.iter().position(|v| v.dist(p) < 6.0 / z) {
                        self.drag = Some(Drag::Vertex { idx, before: self.snapshot() });
                        return;
                    }
                    let hit = self.pcb_hit(p);
                    if inp.double {
                        if let Some(h) = &hit {
                            match h {
                                Sel::Track(_) | Sel::Via(_) | Sel::Pour(_) => {
                                    self.sel = vec![h.clone()];
                                    self.highlight_net = self.sel_net();
                                }
                                _ => self.show_panel("inspector"),
                            }
                            return;
                        }
                    }
                    match hit {
                        Some(h) => {
                            if inp.shift || inp.ctrl {
                                if let Some(i) = self.sel.iter().position(|s| *s == h) {
                                    self.sel.remove(i);
                                } else {
                                    self.sel.push(h);
                                }
                            } else if !self.sel.contains(&h) {
                                self.sel = vec![h];
                            }
                            self.begin_move_pcb(p);
                        }
                        None => {
                            if !inp.shift {
                                self.sel.clear();
                            }
                            self.drag = Some(Drag::Box { start: p });
                        }
                    }
                }
            }
            Tool::Track => {
                if inp.pressed[0] {
                    let (sp, net, solid) = self.pcb_snap(p);
                    match self.route.clone() {
                        None => {
                            let net = net.unwrap_or_default();
                            let w = self.doc.rules.width_for(&net);
                            self.route = Some(Route { pts: vec![sp], layer: self.active_layer, net, width: w, tracks: vec![], vias: vec![] });
                        }
                        Some(r) => {
                            let last = *r.pts.last().unwrap();
                            if last.near(sp, 1e-4) {
                                if inp.double {
                                    self.finish_route();
                                }
                                return;
                            }
                            let path = route45(last, sp);
                            let mut ids = vec![];
                            for _ in 0..path.len() - 1 {
                                ids.push(self.doc.new_id());
                            }
                            let rr = self.route.as_mut().unwrap();
                            if rr.net.is_empty() {
                                if let Some(n) = &net {
                                    if !n.is_empty() {
                                        rr.net = n.clone();
                                        for t in rr.tracks.iter_mut() {
                                            t.net = n.clone();
                                        }
                                        for v in rr.vias.iter_mut() {
                                            v.net = n.clone();
                                        }
                                    }
                                }
                            }
                            for (k, s) in path.windows(2).enumerate() {
                                rr.tracks.push(Track { id: ids[k], a: s[0], b: s[1], width: rr.width, layer: rr.layer, net: rr.net.clone() });
                            }
                            rr.pts.push(sp);
                            let reached = solid && net.as_deref().map(|n| !n.is_empty() && *n == rr.net).unwrap_or(false);
                            if reached || inp.double {
                                self.finish_route();
                            }
                        }
                    }
                }
            }
            Tool::Via => {
                if inp.pressed[0] {
                    let (sp, _, _) = self.pcb_snap(p);
                    let net = self.net_at(sp);
                    let r = self.doc.rules.clone();
                    self.edit("Add via", |a| {
                        let id = a.doc.new_id();
                        a.doc.board.vias.push(Via { id, pos: sp, dia: r.via_dia, drill: r.via_drill, net });
                    });
                }
            }
            Tool::Pour | Tool::Outline | Tool::Measure => {
                if inp.pressed[0] {
                    let s = p.snap(g);
                    self.drag = Some(Drag::Rect { start: s });
                    if self.tool == Tool::Measure {
                        self.measure = Some((s, s));
                    }
                }
            }
            _ => {}
        }
        if self.drag.is_some() {
            self.update_drag_pcb(p);
            if !inp.down[0] {
                self.end_drag_pcb(p, &inp);
            }
        }
    }

    fn begin_move_pcb(&mut self, p: Pt) {
        let comps: Vec<(Sel, Pt)> = self.sel.iter().filter_map(|s| if let Sel::Comp(id) = s { self.doc.comp(*id).and_then(|c| c.pcb.as_ref().filter(|pl| !pl.locked).map(|pl| (s.clone(), pl.pos))) } else { None }).collect();
        if !comps.is_empty() {
            self.drag = Some(Drag::Move { start: p, orig: comps, ends: vec![], moved: false, before: self.snapshot() });
            return;
        }
        let tracks: Vec<(Id, Pt, Pt)> = self.sel.iter().filter_map(|s| if let Sel::Track(id) = s { self.doc.board.tracks.iter().find(|t| t.id == *id).map(|t| (t.id, t.a, t.b)) } else { None }).collect();
        let vias: Vec<(Id, Pt)> = self.sel.iter().filter_map(|s| if let Sel::Via(id) = s { self.doc.board.vias.iter().find(|t| t.id == *id).map(|t| (t.id, t.pos)) } else { None }).collect();
        if !tracks.is_empty() || !vias.is_empty() {
            self.drag = Some(Drag::MoveItems { start: p, before: self.snapshot(), tracks, vias, moved: false });
        }
    }

    fn update_drag_pcb(&mut self, p: Pt) {
        let g = self.s.pcb_grid;
        match &mut self.drag {
            Some(Drag::Move { start, orig, moved, .. }) => {
                let d = (p - *start).snap(g);
                if d.len() > 0.0 {
                    *moved = true;
                }
                let orig = orig.clone();
                for (s, o) in orig {
                    if let Sel::Comp(id) = s {
                        if let Some(pl) = self.doc.comp_mut(id).and_then(|c| c.pcb.as_mut()) {
                            pl.pos = o + d;
                        }
                    }
                }
                self.rev += 1;
            }
            Some(Drag::MoveItems { start, tracks, vias, moved, .. }) => {
                let d = (p - *start).snap(g);
                if d.len() > 0.0 {
                    *moved = true;
                }
                let (tracks, vias) = (tracks.clone(), vias.clone());
                for (id, a, b) in tracks {
                    if let Some(t) = self.doc.board.tracks.iter_mut().find(|t| t.id == id) {
                        t.a = a + d;
                        t.b = b + d;
                    }
                }
                for (id, a) in vias {
                    if let Some(t) = self.doc.board.vias.iter_mut().find(|t| t.id == id) {
                        t.pos = a + d;
                    }
                }
                self.rev += 1;
            }
            Some(Drag::Vertex { idx, .. }) => {
                let i = *idx;
                if let Some(v) = self.doc.board.outline.get_mut(i) {
                    *v = p.snap(g);
                }
                self.rev += 1;
            }
            Some(Drag::Rect { start }) => {
                let s = *start;
                if self.tool == Tool::Measure {
                    self.measure = Some((s, p.snap(g)));
                }
            }
            _ => {}
        }
    }

    fn end_drag_pcb(&mut self, p: Pt, inp: &Input) {
        let g = self.s.pcb_grid;
        match self.drag.take() {
            Some(Drag::Move { moved, before, .. }) | Some(Drag::MoveItems { moved, before, .. }) => {
                if moved {
                    self.commit("Move", before);
                }
            }
            Some(Drag::Vertex { before, .. }) => self.commit("Edit board outline", before),
            Some(Drag::Box { start }) => {
                let b = Bx::new(start, p);
                if b.w() < 0.2 && b.h() < 0.2 {
                    return;
                }
                if !inp.shift {
                    self.sel.clear();
                }
                for c in &self.doc.components {
                    if let Some(pl) = &c.pcb {
                        if b.contains(pl.pos) {
                            self.sel.push(Sel::Comp(c.id));
                        }
                    }
                }
                for t in &self.doc.board.tracks {
                    if b.contains(t.a) && b.contains(t.b) && !self.hidden.contains(&t.layer) {
                        self.sel.push(Sel::Track(t.id));
                    }
                }
                for v in &self.doc.board.vias {
                    if b.contains(v.pos) {
                        self.sel.push(Sel::Via(v.id));
                    }
                }
            }
            Some(Drag::Rect { start }) => {
                let e = p.snap(g);
                let b = Bx::new(start, e);
                match self.tool {
                    Tool::Pour if b.w() > 0.5 && b.h() > 0.5 => {
                        let layer = if self.active_layer.is_copper() { self.active_layer } else { Layer::TopCu };
                        let net = self.pour_net.trim().to_string();
                        self.edit("Add copper pour", |a| {
                            let id = a.doc.new_id();
                            a.doc.board.pours.push(Pour { id, poly: b.corners().to_vec(), layer, net: net.clone(), name: format!("{} pour", net) });
                        });
                        if !self.d.net.nets.iter().any(|n| n.name == self.pour_net.trim()) {
                            self.toast(&format!("No net called '{}' exists yet; the pour is not connected to anything.", self.pour_net.trim()), self.ui.t.warn);
                        }
                    }
                    Tool::Outline if b.w() > 2.0 && b.h() > 2.0 => {
                        self.edit("Set board outline", |a| a.doc.board.outline = b.corners().to_vec());
                        self.toast(&format!("Board outline set to {:.1} × {:.1} mm", b.w(), b.h()), self.ui.t.ok);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn draw_pcb(&mut self) {
        self.pcb_input();
        let t = self.ui.t;
        let r = self.canvas;
        self.ui.clip(r);
        self.draw_canvas_bg(t.pcb_bg);
        let z = self.pcb_cam.zoom;
        // Grid
        let mut step = self.s.pcb_grid.max(0.05);
        while step * z < 10.0 {
            step *= 2.0;
        }
        let tl = self.s2w(vec2(r.x, r.y));
        let br = self.s2w(vec2(r.x + r.w, r.y + r.h));
        let mut gx = (tl.x / step).floor() * step;
        let gc = alpha(WHITE, 0.07);
        while gx <= br.x {
            let mut gy = (tl.y / step).floor() * step;
            while gy <= br.y {
                let s = self.w2s(pt(gx, gy));
                draw_rectangle(s.x.floor(), s.y.floor(), 1.5, 1.5, gc);
                gy += step;
            }
            gx += step;
        }
        // Board substrate
        let outline: Vec<Vec2> = self.doc.board.outline.iter().map(|p| self.w2s(*p)).collect();
        if outline.len() >= 3 {
            fill_poly_screen(&outline, t.board);
        }
        let hl = self.highlight_net.clone();
        let dim = |net: &str| -> f32 {
            match &hl {
                Some(h) if h != net => 0.25,
                _ => 1.0,
            }
        };
        let cu_layers = self.doc.board.copper();
        let mut order: Vec<Layer> = cu_layers.iter().rev().copied().filter(|l| *l != self.active_layer).collect();
        if cu_layers.contains(&self.active_layer) {
            order.push(self.active_layer);
        }
        let pads: Vec<PadInst> = self.d.cu().pads.clone();
        let rules = self.doc.rules.clone();
        // Pours with knockouts
        for l in &order {
            if self.hidden.contains(l) {
                continue;
            }
            // Copper fills on the layer being edited show their clearance gaps; fills on
            // other layers are only a faint tint, so stacked layers don't turn into a muddle.
            let active = *l == self.active_layer;
            let la = if active { 0.34 } else { 0.10 };
            for po in self.doc.board.pours.iter().filter(|p| p.layer == *l) {
                let pts: Vec<Vec2> = po.poly.iter().map(|p| self.w2s(*p)).collect();
                fill_poly_screen(&pts, alpha(layer_color(*l, &t), la * dim(&po.net)));
                if self.sel.contains(&Sel::Pour(po.id)) {
                    for i in 0..pts.len() {
                        dashed(pts[i], pts[(i + 1) % pts.len()], 1.5, 6.0, t.accent);
                    }
                }
                if !active {
                    continue;
                }
                for pad in pads.iter().filter(|p| p.on(*l) && p.net != po.net) {
                    self.draw_pad(pad, rules.clearance_for(&pad.net, &po.net), t.board);
                }
                for tr in self.doc.board.tracks.iter().filter(|x| x.layer == *l && x.net != po.net) {
                    seg(self.w2s(tr.a), self.w2s(tr.b), (tr.width + 2.0 * rules.clearance_for(&tr.net, &po.net)) * z, t.board);
                }
                for v in self.doc.board.vias.iter().filter(|v| v.net != po.net) {
                    let q = self.w2s(v.pos);
                    draw_circle(q.x, q.y, (v.dia / 2.0 + rules.clearance_for(&v.net, &po.net)) * z, t.board);
                }
            }
        }
        // Tracks and SMD pads per layer
        for l in &order {
            if self.hidden.contains(l) {
                continue;
            }
            let active = *l == self.active_layer;
            let base = layer_color(*l, &t);
            let la = if active { 1.0 } else { 0.5 };
            for tr in self.doc.board.tracks.iter().filter(|x| x.layer == *l) {
                let sel = self.sel.contains(&Sel::Track(tr.id));
                let c = if sel { mix(base, WHITE, 0.45) } else { alpha(base, la * dim(&tr.net)) };
                seg(self.w2s(tr.a), self.w2s(tr.b), (tr.width * z).max(1.0), c);
            }
            for pad in pads.iter().filter(|p| p.drill == 0.0 && p.on(*l)) {
                let c = alpha(mix(base, WHITE, 0.1), la * dim(&pad.net));
                self.draw_pad(pad, 0.0, c);
            }
        }
        // Through-hole pads and vias
        let ring = hex(0xC8A24A);
        for pad in pads.iter().filter(|p| p.drill > 0.0) {
            self.draw_pad(pad, 0.0, alpha(ring, dim(&pad.net)));
            let q = self.w2s(pad.pos);
            draw_circle(q.x, q.y, pad.drill / 2.0 * z, t.pcb_bg);
        }
        for v in &self.doc.board.vias {
            let q = self.w2s(v.pos);
            let sel = self.sel.contains(&Sel::Via(v.id));
            draw_circle(q.x, q.y, v.dia / 2.0 * z, if sel { mix(ring, WHITE, 0.5) } else { alpha(hex(0xB9B4A8), dim(&v.net)) });
            draw_circle(q.x, q.y, v.drill / 2.0 * z, t.pcb_bg);
        }
        // Silkscreen & courtyards
        let comps: Vec<Component> = self.doc.components.iter().filter(|c| c.pcb.is_some()).cloned().collect();
        let hover = if self.tool == Tool::Select && self.canvas.contains(self.ui.inp.mouse) && self.ui.free() { self.pcb_hit(self.cursor) } else { None };
        for c in &comps {
            let pl = c.pcb.as_ref().unwrap();
            let silk_layer = if pl.bottom { Layer::BotSilk } else { Layer::TopSilk };
            let Some(part) = self.part(&c.part).cloned() else { continue };
            let Some(fp) = footprint_for(&part, &c.footprint) else { continue };
            let sc = alpha(layer_color(silk_layer, &t), if pl.bottom { 0.55 } else { 0.9 });
            if !self.hidden.contains(&silk_layer) {
                for (a, b) in &fp.silk {
                    let (sa, sb) = (self.w2s(fp_xform(pl, *a)), self.w2s(fp_xform(pl, *b)));
                    draw_line(sa.x, sa.y, sb.x, sb.y, (0.15 * z).max(1.0), sc);
                }
                // The name sits in the middle of the part, sized to fit its outline, so names
                // on a crowded board never pile onto their neighbours.
                let (cw, ch) = if pl.rot % 2 == 1 { (fp.court.y, fp.court.x) } else { (fp.court.x, fp.court.y) };
                let chars = c.designator.chars().count().max(1) as f32;
                // At most 1 mm tall, the usual silkscreen size.
                let h_mm = (ch * 2.0 * 0.45).min(cw * 2.0 * 0.85 / (chars * 0.62)).min(1.0);
                let fs = h_mm * z * 1.3;
                if fs >= 6.0 {
                    let q = self.w2s(pl.pos);
                    self.ui.text_c(&c.designator, q.x, q.y, fs.min(40.0), alpha(sc, 0.8));
                }
            }
            let sel = self.sel.contains(&Sel::Comp(c.id));
            if sel || hover.as_ref() == Some(&Sel::Comp(c.id)) {
                if let Some(b) = self.comp_court(c) {
                    let a = self.w2s(b.min);
                    let bb = self.w2s(b.max);
                    let rr = Rect::new(a.x, a.y, bb.x - a.x, bb.y - a.y);
                    draw_rectangle(rr.x, rr.y, rr.w, rr.h, alpha(t.accent, if sel { 0.14 } else { 0.07 }));
                    draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 1.0, alpha(t.accent, if sel { 0.95 } else { 0.5 }));
                }
            }
            if pl.locked && z > 6.0 {
                super::icons::draw(super::icons::Icon::Lock, self.w2s(pl.pos), 5.0, alpha(t.text3, 0.8));
            }
        }
        // Pad numbers and net names when zoomed in
        if z > 18.0 {
            for pad in &pads {
                let q = self.w2s(pad.pos);
                let fs = (pad.size.x.min(pad.size.y) * z * 0.45).min(16.0);
                if fs < 6.0 {
                    continue;
                }
                self.ui.text_c(&pad.num, q.x, q.y - if pad.net.is_empty() { 0.0 } else { fs * 0.45 }, fs, alpha(WHITE, 0.9));
                if !pad.net.is_empty() {
                    self.ui.text_c(&pad.net, q.x, q.y + fs * 0.5, fs * 0.75, alpha(WHITE, 0.7));
                }
            }
        }
        // Board outline
        let oc = layer_color(Layer::Outline, &t);
        if !self.hidden.contains(&Layer::Outline) {
            for i in 0..outline.len() {
                draw_line(outline[i].x, outline[i].y, outline[(i + 1) % outline.len()].x, outline[(i + 1) % outline.len()].y, 1.5, oc);
            }
            if self.tool == Tool::Select {
                for v in &outline {
                    let near = (*v - self.ui.inp.mouse).length() < 8.0;
                    draw_rectangle(v.x - 3.5, v.y - 3.5, 7.0, 7.0, if near { t.accent } else { alpha(oc, 0.8) });
                }
            }
        }
        for d in &self.doc.board.dims {
            self.draw_dim(d.a, d.b, if self.sel.contains(&Sel::Dim(d.id)) { t.accent } else { layer_color(Layer::Doc, &t) });
        }
        // Ratsnest
        if self.show_ratsnest {
            for (a, b, n) in &self.d.cu().ratsnest {
                let c = if hl.as_deref() == Some(n.as_str()) { t.warn } else { alpha(WHITE, 0.55) };
                draw_line(self.w2s(*a).x, self.w2s(*a).y, self.w2s(*b).x, self.w2s(*b).y, 1.0, c);
            }
        }
        // DRC markers
        if self.s.live_checks {
            for i in self.d.drc.iter().filter(|i| i.sev == Severity::Error && i.at == Where::Board && i.code != "DRC-UNPLACED") {
                let q = self.w2s(i.pos);
                draw_circle_lines(q.x, q.y, 7.0, 1.5, t.error);
                draw_line(q.x - 4.0, q.y - 4.0, q.x + 4.0, q.y + 4.0, 1.5, t.error);
                draw_line(q.x - 4.0, q.y + 4.0, q.x + 4.0, q.y - 4.0, 1.5, t.error);
            }
        }
        // Route preview
        if let Some(rt) = self.route.clone() {
            let c = layer_color(rt.layer, &t);
            for tr in &rt.tracks {
                seg(self.w2s(tr.a), self.w2s(tr.b), (tr.width * z).max(1.0), layer_color(tr.layer, &t));
            }
            for v in &rt.vias {
                let q = self.w2s(v.pos);
                draw_circle(q.x, q.y, v.dia / 2.0 * z, hex(0xB9B4A8));
                draw_circle(q.x, q.y, v.drill / 2.0 * z, t.pcb_bg);
            }
            let (sp, _, _) = self.pcb_snap(self.cursor);
            let last = *rt.pts.last().unwrap();
            let path = route45(last, sp);
            for s in path.windows(2) {
                seg(self.w2s(s[0]), self.w2s(s[1]), (rt.width * z).max(1.0), alpha(c, 0.55));
                // Live clearance halo
                seg(self.w2s(s[0]), self.w2s(s[1]), ((rt.width + 2.0 * self.doc.rules.clearance) * z).max(1.0), alpha(c, 0.08));
            }
            let len: f32 = rt.tracks.iter().map(|t| t.a.dist(t.b)).sum::<f32>() + path.windows(2).map(|s| s[0].dist(s[1])).sum::<f32>();
            let q = self.ui.inp.mouse;
            let label = format!("{}  ·  {}  ·  {:.2} mm wide  ·  {:.1} mm", if rt.net.is_empty() { "no net" } else { &rt.net }, rt.layer.short(), rt.width, len);
            let w = self.ui.text_w(&label, 12.0) + 14.0;
            self.ui.rrect(Rect::new(q.x + 16.0, q.y + 14.0, w, 22.0), 4.0, alpha(t.panel, 0.92));
            self.ui.text(&label, q.x + 23.0, q.y + 25.0, 12.0, t.text);
        } else if self.tool == Tool::Track && self.canvas.contains(self.ui.inp.mouse) {
            let (sp, net, solid) = self.pcb_snap(self.cursor);
            let q = self.w2s(sp);
            if solid {
                draw_circle_lines(q.x, q.y, 8.0, 1.5, t.accent);
                if let Some(n) = net {
                    if !n.is_empty() {
                        self.ui.text(&n, q.x + 12.0, q.y - 10.0, 12.0, t.accent);
                    }
                }
            }
        }
        // Measure, pour and outline rectangles
        if let Some((a, b)) = self.measure {
            self.draw_dim(a, b, t.warn);
        }
        if let Some(Drag::Rect { start }) = &self.drag {
            if self.tool != Tool::Measure {
                let a = self.w2s(*start);
                let b = self.w2s(self.cursor.snap(self.s.pcb_grid));
                let rr = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
                let c = if self.tool == Tool::Pour { layer_color(self.active_layer, &t) } else { oc };
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, alpha(c, 0.15));
                draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 1.5, c);
                let s = self.cursor.snap(self.s.pcb_grid) - *start;
                self.ui.text(&format!("{:.2} × {:.2} mm", s.x.abs(), s.y.abs()), rr.x + rr.w + 8.0, rr.y + rr.h + 8.0, 12.0, t.text);
            }
        }
        if let Some(Drag::Box { start }) = &self.drag {
            let a = self.w2s(*start);
            let b = self.ui.inp.mouse;
            let rr = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
            draw_rectangle(rr.x, rr.y, rr.w, rr.h, alpha(t.accent, 0.08));
            draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 1.0, alpha(t.accent, 0.7));
        }
        if self.tool != Tool::Select && self.canvas.contains(self.ui.inp.mouse) && self.route.is_none() {
            let q = self.w2s(self.cursor.snap(self.s.pcb_grid));
            draw_line(q.x - 9.0, q.y, q.x + 9.0, q.y, 1.0, alpha(t.accent, 0.8));
            draw_line(q.x, q.y - 9.0, q.x, q.y + 9.0, 1.0, alpha(t.accent, 0.8));
        }
        self.draw_flash();
        // Empty board hint
        if self.doc.components.iter().all(|c| c.pcb.is_none()) {
            let cx = r.x + r.w / 2.0;
            let cy = r.y + r.h - 70.0;
            let msg = if self.doc.components.is_empty() { "Draw your circuit in the Schematic first — parts then come over to the board." } else { "Your schematic has parts that are not on the board yet." };
            self.ui.text_c(msg, cx, cy, 14.0, t.text2);
            if !self.doc.components.is_empty() && self.ui.button("upd", Rect::new(cx - 110.0, cy + 14.0, 220.0, 32.0), "Update board from schematic", true) {
                self.run("pcb.update");
            }
        }
        self.ui.unclip();
    }

    fn draw_dim(&self, a: Pt, b: Pt, c: Color) {
        let (sa, sb) = (self.w2s(a), self.w2s(b));
        draw_line(sa.x, sa.y, sb.x, sb.y, 1.5, c);
        draw_circle(sa.x, sa.y, 3.0, c);
        draw_circle(sb.x, sb.y, 3.0, c);
        let d = b - a;
        let txt = if self.s.mil { format!("{:.1} mil  (Δx {:.1}, Δy {:.1})", d.len() / 0.0254, d.x.abs() / 0.0254, d.y.abs() / 0.0254) } else { format!("{:.3} mm  (Δx {:.2}, Δy {:.2})", d.len(), d.x.abs(), d.y.abs()) };
        let m = (sa + sb) * 0.5;
        let w = self.ui.text_w(&txt, 12.0) + 12.0;
        self.ui.rrect(Rect::new(m.x - w / 2.0, m.y - 24.0, w, 20.0), 4.0, alpha(self.ui.t.panel, 0.9));
        self.ui.text_c(&txt, m.x, m.y - 14.0, 12.0, c);
    }
}
