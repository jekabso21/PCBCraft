//! Schematic editor canvas: drawing and interaction.

use super::app::*;
use super::kit::*;
use crate::engine::geom::*;
use crate::engine::model::*;
use crate::engine::netlist::{sch_pin_dir, sch_pin_pos};
use crate::engine::ops;
use crate::engine::templates::dir_vec;
use macroquad::prelude::*;

/// Text smaller than this many pixels is not drawn: it would only be a smudge, and
/// enlarging it instead makes it spill over the drawing.
pub const MIN_TEXT_PX: f32 = 3.5;

/// Font size in pixels for text whose letters are `height` schematic units tall.
pub fn sch_font_px(height: f32, zoom: f32) -> f32 {
    height * zoom * 1.3
}

pub fn sym_bbox(c: &Component, part: &PartDef) -> Bx {
    let mut b = Bx::empty();
    let xf = |p: Pt| c.pos + (if c.mirror { p.mirror_x() } else { p }).rot(c.rot);
    let h = part.symbol.half;
    for q in [pt(-h.x, -h.y), pt(h.x, h.y), pt(-h.x, h.y), pt(h.x, -h.y)] {
        b.add_pt(xf(q));
    }
    for p in &part.symbol.pins {
        b.add_pt(sch_pin_pos(c, p));
    }
    if part.power_port {
        b = b.grow(4.0);
    }
    b
}

pub fn label_left(sheet: &Sheet, l: &NetLabel) -> bool {
    for w in &sheet.wires {
        if w.a.near(l.pos, 0.01) && w.b.x > l.pos.x + 0.01 {
            return true;
        }
        if w.b.near(l.pos, 0.01) && w.a.x > l.pos.x + 0.01 {
            return true;
        }
    }
    false
}

/// The direction a label's text runs from its connection point (a unit step, y down).
pub fn label_dir(sheet: &Sheet, l: &NetLabel) -> Pt {
    if l.style == LABEL_FLAG {
        return if label_left(sheet, l) { pt(-1.0, 0.0) } else { pt(1.0, 0.0) };
    }
    match l.angle {
        90 => pt(0.0, -1.0),
        180 => pt(-1.0, 0.0),
        270 => pt(0.0, 1.0),
        _ => pt(1.0, 0.0),
    }
}

impl App {
    fn sch_hit(&self, p: Pt) -> Option<Sel> {
        let tol = 5.0 / self.sch_cam.zoom.max(0.2);
        let sh = self.doc.sheet(self.sheet)?;
        for l in sh.labels.iter().rev() {
            let w = self.ui.text_w(l.text(), 12.0) / self.sch_cam.zoom.max(0.2) + 14.0;
            let d = label_dir(sh, l);
            let side = pt(d.y.abs(), d.x.abs()) * 7.0;
            let far = l.pos + d * w;
            let b = Bx::new(pt(l.pos.x.min(far.x), l.pos.y.min(far.y)) - side, pt(l.pos.x.max(far.x), l.pos.y.max(far.y)) + side);
            if b.contains(p) {
                return Some(Sel::Label(l.id));
            }
        }
        for n in &sh.noconnects {
            if n.pos.dist(p) < 6.0 {
                return Some(Sel::NoConn(n.id));
            }
        }
        for t in &sh.texts {
            let w = self.ui.text_w(&t.text, 13.0) / self.sch_cam.zoom;
            if Bx::new(t.pos - pt(0.0, 8.0), t.pos + pt(w, 8.0)).contains(p) {
                return Some(Sel::Text(t.id));
            }
        }
        for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet).rev() {
            if let Some(part) = self.part(&c.part) {
                let h = part.symbol.half;
                let xf = |q: Pt| c.pos + (if c.mirror { q.mirror_x() } else { q }).rot(c.rot);
                let body = Bx::new(xf(pt(-h.x, -h.y)), xf(pt(h.x, h.y))).grow(2.0);
                if body.contains(p) {
                    return Some(Sel::Comp(c.id));
                }
            }
        }
        for w in &sh.wires {
            if dist_pt_seg(p, w.a, w.b) < tol {
                return Some(Sel::Wire(w.id));
            }
        }
        for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet).rev() {
            if let Some(part) = self.part(&c.part) {
                if sym_bbox(c, part).contains(p) {
                    return Some(Sel::Comp(c.id));
                }
            }
        }
        None
    }

    /// Is there something to connect to at p (pin, wire, label)?
    fn sch_connectable(&self, p: Pt) -> bool {
        let Some(sh) = self.doc.sheet(self.sheet) else { return false };
        if sh.wires.iter().any(|w| dist_pt_seg(p, w.a, w.b) < 0.01) || sh.labels.iter().any(|l| l.pos.near(p, 0.01)) {
            return true;
        }
        self.doc.components.iter().filter(|c| c.sheet == self.sheet).any(|c| self.part(&c.part).map(|pt_| pt_.symbol.pins.iter().any(|pp| sch_pin_pos(c, pp).near(p, 0.01))).unwrap_or(false))
    }

    /// Snap to the nearest pin within a few pixels, else to the grid.
    fn sch_snap(&self, p: Pt) -> Pt {
        let r = 8.0 / self.sch_cam.zoom;
        let mut best = (r, None);
        for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet) {
            if let Some(part) = self.part(&c.part) {
                for pp in &part.symbol.pins {
                    let q = sch_pin_pos(c, pp);
                    let d = q.dist(p);
                    if d < best.0 {
                        best = (d, Some(q));
                    }
                }
            }
        }
        best.1.unwrap_or_else(|| p.snap(self.s.sch_grid))
    }

    fn sch_input(&mut self) {
        let inp = self.ui.inp.clone();
        let inside = self.canvas.contains(inp.mouse) && self.ui.free() && !self.ctx_rect.contains(inp.mouse);
        let p = self.s2w(inp.mouse);
        if inside {
            self.cursor = p;
        }
        // Pan & zoom
        if let Some(Drag::Pan { mouse, center }) = self.drag.clone() {
            if inp.down[2] || (inp.down[0] && self.space_pan) {
                let d = (inp.mouse - mouse) / self.sch_cam.zoom;
                self.sch_cam.center = center - pt(d.x, d.y);
                return;
            } else {
                self.drag = None;
            }
        }
        self.space_pan = !self.ui.typing() && inp.keys_down.contains(&KeyCode::Space) && self.wire.is_none();
        if !inside {
            if inp.released[0] {
                self.lib_drag = None;
            }
            if self.drag.is_some() && !inp.down[0] {
                self.end_drag_sch(p, &inp);
            }
            if let Some(Drag::Move { .. }) | Some(Drag::Box { .. }) = &self.drag {
                self.update_drag_sch(p);
            }
            return;
        }
        if inp.wheel != 0.0 {
            self.zoom_at(if inp.wheel > 0.0 { 1.15 } else { 1.0 / 1.15 }, inp.mouse);
        }
        if inp.pressed[2] || (inp.pressed[0] && self.space_pan) {
            if inp.pressed[2] && (self.wire.is_some() || self.tool == Tool::Place) {
                // right click ends the wire / cancels placement
            } else {
                self.drag = Some(Drag::Pan { mouse: inp.mouse, center: self.sch_cam.center });
                return;
            }
        }
        if inp.pressed[1] {
            if self.wire.is_some() {
                self.wire = None;
            } else if self.tool != Tool::Select {
                self.set_tool(Tool::Select);
            }
            return;
        }
        // Drop from library
        if inp.released[0] {
            if let Some(pid) = self.lib_drag.take() {
                let sp = self.sch_snap(p);
                let sheet = self.sheet;
                let mut nid = 0;
                self.edit("Place part", |a| nid = ops::add_component(&mut a.doc, &a.lib, &pid, sheet, sp).unwrap_or(0));
                if nid == 0 {
                    // personal library part
                    if let Some(up) = self.user_parts.iter().find(|q| q.id == pid).cloned() {
                        self.edit("Place part", |a| {
                            if !a.doc.custom_parts.iter().any(|q| q.id == up.id) {
                                a.doc.custom_parts.push(up.clone());
                            }
                            nid = ops::add_component(&mut a.doc, &a.lib, &up.id, sheet, sp).unwrap_or(0);
                        });
                    }
                }
                self.sel = vec![Sel::Comp(nid)];
                return;
            }
        }
        let sp = self.sch_snap(p);
        match self.tool {
            Tool::Select => {
                if inp.pressed[0] {
                    let hit = self.sch_hit(p);
                    if inp.double {
                        if let Some(Sel::Comp(id)) = hit {
                            self.sel = vec![Sel::Comp(id)];
                            self.show_panel("inspector");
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
                            self.begin_move_sch(p);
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
            Tool::Wire => {
                if inp.pressed[0] {
                    match self.wire.clone() {
                        None => self.wire = Some(vec![sp]),
                        Some(w) => {
                            let start = *w.last().unwrap();
                            if start.near(sp, 0.01) {
                                if inp.double {
                                    self.wire = None;
                                }
                                return;
                            }
                            let path = route_ortho(start, sp, self.wire_hfirst);
                            let connects = self.sch_connectable(sp);
                            let sheet = self.sheet;
                            self.edit("Draw wire", |a| {
                                for s in path.windows(2) {
                                    let id = a.doc.new_id();
                                    if let Some(sh) = a.doc.sheet_mut(sheet) {
                                        sh.wires.push(Wire { id, a: s[0], b: s[1] });
                                    }
                                }
                            });
                            if connects || inp.double {
                                self.wire = None;
                            } else {
                                self.wire = Some(vec![sp]);
                            }
                        }
                    }
                }
            }
            Tool::Label => {
                if inp.pressed[0] {
                    let name = self.label_name.trim().to_string();
                    if name.is_empty() {
                        self.toast("Type a net name in the bar above the canvas first.", self.ui.t.warn);
                        return;
                    }
                    let sheet = self.sheet;
                    self.edit("Add net label", |a| {
                        let id = a.doc.new_id();
                        if let Some(sh) = a.doc.sheet_mut(sheet) {
                            sh.labels.push(NetLabel::new(id, sp, name.clone()));
                        }
                    });
                    // Auto-increment trailing numbers (D0 → D1) for buses.
                    let digits: String = name.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                    if !digits.is_empty() {
                        let n: u64 = digits.parse().unwrap_or(0);
                        self.label_name = format!("{}{}", &name[..name.len() - digits.len()], n + 1);
                    }
                }
            }
            Tool::NoConnect => {
                if inp.pressed[0] {
                    let sheet = self.sheet;
                    self.edit("Add no-connect flag", |a| {
                        let id = a.doc.new_id();
                        if let Some(sh) = a.doc.sheet_mut(sheet) {
                            sh.noconnects.push(NoConnect { id, pos: sp });
                        }
                    });
                }
            }
            Tool::Text => {
                if inp.pressed[0] {
                    let sheet = self.sheet;
                    let text = self.note_text.clone();
                    self.edit("Add note", |a| {
                        let id = a.doc.new_id();
                        if let Some(sh) = a.doc.sheet_mut(sheet) {
                            sh.texts.push(SheetText { id, pos: sp, text });
                        }
                    });
                }
            }
            Tool::Place => {
                if inp.pressed[0] {
                    if let Some(pid) = self.placing.clone() {
                        let sheet = self.sheet;
                        let rot = self.ghost_rot;
                        let up = self.user_parts.iter().find(|q| q.id == pid).cloned();
                        let mut nid = 0;
                        self.edit("Place part", |a| {
                            if let Some(up) = up {
                                if a.lib.get(&a.doc.custom_parts, &up.id).is_none() {
                                    a.doc.custom_parts.push(up);
                                }
                            }
                            if let Some(id) = ops::add_component(&mut a.doc, &a.lib, &pid, sheet, sp) {
                                a.doc.comp_mut(id).unwrap().rot = rot;
                                nid = id;
                            }
                        });
                        self.sel = vec![Sel::Comp(nid)];
                        if !inp.shift {
                            self.set_tool(Tool::Select);
                        }
                    }
                }
            }
            _ => {}
        }
        if self.drag.is_some() {
            self.update_drag_sch(p);
            if !inp.down[0] {
                self.end_drag_sch(p, &inp);
            }
        }
    }

    fn begin_move_sch(&mut self, p: Pt) {
        let mut orig = vec![];
        let mut ends = vec![];
        let sheet = self.sheet;
        let mut pins: Vec<Pt> = vec![];
        for s in &self.sel {
            match s {
                Sel::Comp(id) => {
                    if let Some(c) = self.doc.comp(*id) {
                        orig.push((s.clone(), c.pos));
                        if let Some(part) = self.part(&c.part) {
                            for pp in &part.symbol.pins {
                                pins.push(sch_pin_pos(c, pp));
                            }
                        }
                    }
                }
                Sel::Label(id) => {
                    if let Some(l) = self.doc.sheet(sheet).and_then(|sh| sh.labels.iter().find(|l| l.id == *id)) {
                        orig.push((s.clone(), l.pos));
                        pins.push(l.pos);
                    }
                }
                Sel::NoConn(id) => {
                    if let Some(l) = self.doc.sheet(sheet).and_then(|sh| sh.noconnects.iter().find(|l| l.id == *id)) {
                        orig.push((s.clone(), l.pos));
                    }
                }
                Sel::Text(id) => {
                    if let Some(l) = self.doc.sheet(sheet).and_then(|sh| sh.texts.iter().find(|l| l.id == *id)) {
                        orig.push((s.clone(), l.pos));
                    }
                }
                _ => {}
            }
        }
        if let Some(sh) = self.doc.sheet(sheet) {
            for w in &sh.wires {
                let whole = self.sel.contains(&Sel::Wire(w.id));
                if whole || pins.iter().any(|q| q.near(w.a, 0.01)) {
                    ends.push((w.id, true, w.a));
                }
                if whole || pins.iter().any(|q| q.near(w.b, 0.01)) {
                    ends.push((w.id, false, w.b));
                }
            }
        }
        self.drag = Some(Drag::Move { start: p, orig, ends, moved: false, before: self.snapshot() });
    }

    fn update_drag_sch(&mut self, p: Pt) {
        let grid = self.s.sch_grid;
        if let Some(Drag::Move { start, orig, ends, moved, .. }) = &mut self.drag {
            let d = (p - *start).snap(grid);
            if d.len() > 0.0 {
                *moved = true;
            }
            let (orig, ends) = (orig.clone(), ends.clone());
            let sheet = self.sheet;
            for (s, o) in orig {
                match s {
                    Sel::Comp(id) => {
                        if let Some(c) = self.doc.comp_mut(id) {
                            c.pos = o + d;
                        }
                    }
                    Sel::Label(id) => {
                        if let Some(l) = self.doc.sheet_mut(sheet).and_then(|sh| sh.labels.iter_mut().find(|l| l.id == id)) {
                            l.pos = o + d;
                        }
                    }
                    Sel::NoConn(id) => {
                        if let Some(l) = self.doc.sheet_mut(sheet).and_then(|sh| sh.noconnects.iter_mut().find(|l| l.id == id)) {
                            l.pos = o + d;
                        }
                    }
                    Sel::Text(id) => {
                        if let Some(l) = self.doc.sheet_mut(sheet).and_then(|sh| sh.texts.iter_mut().find(|l| l.id == id)) {
                            l.pos = o + d;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(sh) = self.doc.sheet_mut(sheet) {
                for (wid, is_a, o) in ends {
                    if let Some(w) = sh.wires.iter_mut().find(|w| w.id == wid) {
                        if is_a {
                            w.a = o + d;
                        } else {
                            w.b = o + d;
                        }
                    }
                }
            }
            self.rev += 1;
        }
    }

    fn end_drag_sch(&mut self, p: Pt, inp: &Input) {
        match self.drag.take() {
            Some(Drag::Move { moved, before, .. }) => {
                if moved {
                    if let Some(sh) = self.doc.sheet_mut(self.sheet) {
                        ops::merge_wires(sh);
                    }
                    self.commit("Move", before);
                }
            }
            Some(Drag::Box { start }) => {
                let b = Bx::new(start, p);
                if b.w() < 2.0 && b.h() < 2.0 {
                    return;
                }
                if !inp.shift {
                    self.sel.clear();
                }
                for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet) {
                    if b.contains(c.pos) {
                        self.sel.push(Sel::Comp(c.id));
                    }
                }
                if let Some(sh) = self.doc.sheet(self.sheet) {
                    for w in &sh.wires {
                        if b.contains(w.a) && b.contains(w.b) {
                            self.sel.push(Sel::Wire(w.id));
                        }
                    }
                    for l in &sh.labels {
                        if b.contains(l.pos) {
                            self.sel.push(Sel::Label(l.id));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn draw_sch(&mut self) {
        self.sch_input();
        let t = self.ui.t;
        let r = self.canvas;
        self.ui.clip(r);
        self.draw_canvas_bg(t.canvas);
        // Grid
        let z = self.sch_cam.zoom;
        let mut step = self.s.sch_grid;
        while step * z < 9.0 {
            step *= 5.0;
        }
        let tl = self.s2w(vec2(r.x, r.y));
        let br = self.s2w(vec2(r.x + r.w, r.y + r.h));
        let mut gx = (tl.x / step).floor() * step;
        while gx <= br.x {
            let mut gy = (tl.y / step).floor() * step;
            while gy <= br.y {
                let s = self.w2s(pt(gx, gy));
                let major = ((gx / (step * 10.0)).round() * step * 10.0 - gx).abs() < 1e-3 && ((gy / (step * 10.0)).round() * step * 10.0 - gy).abs() < 1e-3;
                draw_rectangle(s.x.floor(), s.y.floor(), if major { 2.0 } else { 1.5 }, if major { 2.0 } else { 1.5 }, if major { t.grid_major } else { t.grid });
                gy += step;
            }
            gx += step;
        }
        // Sheet frame and title block
        let f0 = self.w2s(pt(0.0, 0.0));
        let page = self.doc.page(self.sheet);
        let f1 = self.w2s(page);
        draw_rectangle_lines(f0.x, f0.y, f1.x - f0.x, f1.y - f0.y, 1.5, t.sch_frame);
        let tb0 = self.w2s(pt(page.x - 300.0, page.y - 50.0));
        draw_rectangle_lines(tb0.x, tb0.y, f1.x - tb0.x, f1.y - tb0.y, 1.0, t.sch_frame);
        if z > 0.5 {
            let sheet_name = self.doc.sheet(self.sheet).map(|s| s.name.clone()).unwrap_or_default();
            let idx = self.doc.sheets.iter().position(|s| s.id == self.sheet).unwrap_or(0) + 1;
            let fs = (12.0 * z / 1.4).clamp(8.0, 22.0);
            self.ui.text_b(&self.doc.name, tb0.x + 8.0 * z / 1.4, tb0.y + (f1.y - tb0.y) * 0.32, fs, t.sch_text);
            self.ui.text(&format!("{}  ·  sheet {} of {}", sheet_name, idx, self.doc.sheets.len()), tb0.x + 8.0 * z / 1.4, tb0.y + (f1.y - tb0.y) * 0.72, fs * 0.85, t.text2);
        }
        let th = (1.6 * z / 1.4).clamp(1.0, 3.2);
        let hl = self.highlight_net.clone().or_else(|| self.sel_net());
        let Some(sheet) = self.doc.sheet(self.sheet).cloned() else {
            self.ui.unclip();
            return;
        };
        // Wires
        for w in &sheet.wires {
            let on = hl.is_some() && self.d.net.wire_net.get(&w.id) == hl.as_ref();
            let sel = self.sel.contains(&Sel::Wire(w.id));
            let c = if sel { t.accent } else if on { mix(t.sch_wire, WHITE, 0.35) } else { t.sch_wire };
            if on || sel {
                seg(self.w2s(w.a), self.w2s(w.b), th + 4.0, alpha(c, 0.25));
            }
            seg(self.w2s(w.a), self.w2s(w.b), th, c);
        }
        for (s, p) in &self.d.net.junctions {
            if *s == self.sheet {
                let q = self.w2s(*p);
                draw_circle(q.x, q.y, (3.2 * z / 1.4).clamp(2.5, 6.0), t.sch_wire);
            }
        }
        // Components
        let comps: Vec<Component> = self.doc.components.iter().filter(|c| c.sheet == self.sheet).cloned().collect();
        let hover = if self.tool == Tool::Select && self.canvas.contains(self.ui.inp.mouse) && self.ui.free() { self.sch_hit(self.cursor) } else { None };
        for c in &comps {
            let Some(part) = self.part(&c.part).cloned() else { continue };
            let sel = self.sel.contains(&Sel::Comp(c.id));
            let hov = hover == Some(Sel::Comp(c.id));
            if sel || hov {
                let b = sym_bbox(c, &part).grow(4.0);
                let a = self.w2s(b.min);
                let bb = self.w2s(b.max);
                let rr = Rect::new(a.x, a.y, bb.x - a.x, bb.y - a.y);
                self.ui.rrect(rr, 4.0, alpha(t.accent, if sel { 0.12 } else { 0.06 }));
                self.ui.rrect_line(rr, 4.0, 1.0, alpha(t.accent, if sel { 0.9 } else { 0.4 }));
            }
            self.draw_symbol(c, &part, 1.0, hl.as_deref());
        }
        // Labels
        for l in &sheet.labels {
            let sel = self.sel.contains(&Sel::Label(l.id));
            self.draw_label(l.pos, l.text(), if sel { t.accent } else { t.sch_label }, 1.0, label_dir(&sheet, l), l.style);
        }
        for n in &sheet.noconnects {
            let q = self.w2s(n.pos);
            let s = 5.0 * z / 1.4;
            let c = if self.sel.contains(&Sel::NoConn(n.id)) { t.accent } else { t.error };
            draw_line(q.x - s, q.y - s, q.x + s, q.y + s, th, c);
            draw_line(q.x - s, q.y + s, q.x + s, q.y - s, th, c);
        }
        for tx in &sheet.texts {
            let q = self.w2s(tx.pos);
            let c = if self.sel.contains(&Sel::Text(tx.id)) { t.accent } else { t.text2 };
            let fs = (13.0 * z / 1.4).min(28.0);
            if fs >= MIN_TEXT_PX {
                self.ui.text(&tx.text, q.x, q.y, fs, c);
            }
        }
        // Unconnected pin hints
        if self.s.live_checks {
            for (cid, _, p, s) in &self.d.net.unconnected_pins {
                if *s == self.sheet && self.doc.comp(*cid).is_some() {
                    let q = self.w2s(*p);
                    let pulse = 0.5 + 0.5 * (self.ui.inp.time as f32 * 3.0).sin();
                    draw_circle_lines(q.x, q.y, 5.0 + pulse * 1.5, 1.5, alpha(t.error, 0.85));
                }
            }
            for (s, p) in &self.d.net.dangling_wire_ends {
                if *s == self.sheet {
                    let q = self.w2s(*p);
                    draw_rectangle_lines(q.x - 4.0, q.y - 4.0, 8.0, 8.0, 1.5, alpha(t.warn, 0.9));
                }
            }
        }
        // Tool previews
        let cur = self.sch_snap(self.cursor);
        let in_canvas = self.canvas.contains(self.ui.inp.mouse);
        if let Some(w) = &self.wire {
            let start = *w.last().unwrap();
            let path = route_ortho(start, cur, self.wire_hfirst);
            for s in path.windows(2) {
                seg(self.w2s(s[0]), self.w2s(s[1]), th, alpha(t.sch_wire, 0.7));
            }
        }
        if in_canvas {
            match self.tool {
                Tool::Wire | Tool::Label | Tool::NoConnect | Tool::Text => {
                    let q = self.w2s(cur);
                    draw_line(q.x - 8.0, q.y, q.x + 8.0, q.y, 1.0, t.accent);
                    draw_line(q.x, q.y - 8.0, q.x, q.y + 8.0, 1.0, t.accent);
                    if self.tool == Tool::Label {
                        let n = self.label_name.clone();
                        self.draw_label(cur, &n, alpha(t.sch_label, 0.6), 0.6, pt(1.0, 0.0), LABEL_FLAG);
                    }
                    if self.sch_connectable(cur) {
                        draw_circle_lines(q.x, q.y, 6.0, 1.5, t.accent);
                    }
                }
                Tool::Place => {
                    if let Some(pid) = self.placing.clone() {
                        if let Some(part) = self.part(&pid).cloned() {
                            let ghost = Component { id: 0, part: pid, designator: format!("{}?", part.prefix), value: part.value.clone(), sheet: self.sheet, pos: cur, rot: self.ghost_rot, mirror: false, pcb: None, fields: Default::default(), footprint: String::new(), unit: 0, unit_of: None, ref_at: None, val_at: None, hide_texts: 0, text_size: 0.0 };
                            self.draw_symbol(&ghost, &part, 0.55, None);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(pid) = self.lib_drag.clone() {
            if in_canvas {
                if let Some(part) = self.part(&pid).cloned() {
                    let ghost = Component { id: 0, part: pid, designator: format!("{}?", part.prefix), value: part.value.clone(), sheet: self.sheet, pos: cur, rot: 0, mirror: false, pcb: None, fields: Default::default(), footprint: String::new(), unit: 0, unit_of: None, ref_at: None, val_at: None, hide_texts: 0, text_size: 0.0 };
                    self.draw_symbol(&ghost, &part, 0.55, None);
                }
            }
        }
        if let Some(Drag::Box { start }) = &self.drag {
            let a = self.w2s(*start);
            let b = self.ui.inp.mouse;
            let rr = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
            draw_rectangle(rr.x, rr.y, rr.w, rr.h, alpha(t.accent, 0.08));
            draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 1.0, alpha(t.accent, 0.7));
        }
        self.draw_flash();
        self.draw_empty_hint();
        self.ui.unclip();
    }

    pub fn draw_flash(&self) {
        if let Some((p, t0)) = self.flash {
            let age = (self.ui.inp.time - t0) as f32;
            if age < 1.6 {
                let q = self.w2s(p);
                let rr = 10.0 + age * 40.0;
                draw_circle_lines(q.x, q.y, rr, 2.5, alpha(self.ui.t.warn, 1.0 - age / 1.6));
                draw_circle_lines(q.x, q.y, 12.0, 2.0, alpha(self.ui.t.warn, 1.0 - age / 1.6));
            }
        }
    }

    fn draw_empty_hint(&self) {
        if self.view == View::Sch && self.doc.components.iter().all(|c| c.sheet != self.sheet) && self.doc.sheet(self.sheet).map(|s| s.wires.is_empty()).unwrap_or(true) {
            let t = self.ui.t;
            let c = vec2(self.canvas.x + self.canvas.w / 2.0, self.canvas.y + self.canvas.h / 2.0);
            self.ui.text_c("This sheet is empty", c.x, c.y - 24.0, 18.0, t.text2);
            self.ui.text_c("Pick a part from the Library on the left (or press P), then click here to place it.", c.x, c.y + 4.0, 13.0, t.text3);
            self.ui.text_c("Then use the Wire tool (W) to connect pins.", c.x, c.y + 24.0, 13.0, t.text3);
        }
    }

    /// Text centred on `centre`, turned to read from bottom to top (as vertical text in
    /// schematics does).
    pub fn vtext(&self, s: &str, centre: Vec2, fs: f32, c: Color) {
        let w = self.ui.text_w(s, fs);
        self.ui.text_rot(s, (centre.x + fs * 0.36).round(), (centre.y + w / 2.0).round(), fs, c, -std::f32::consts::FRAC_PI_2);
    }

    /// Text centred on `q`, horizontal or vertical.
    pub fn sch_text(&self, s: &str, q: Vec2, fs: f32, c: Color, vertical: bool) {
        if vertical {
            self.vtext(s, q, fs, c);
        } else {
            self.ui.text_c(s, q.x, q.y, fs, c);
        }
    }

    /// A net label. `dir` is the direction its text runs from the connection point `p`.
    pub fn draw_label(&self, p: Pt, name: &str, c: Color, a: f32, dir: Pt, style: u8) {
        let z = self.sch_cam.zoom;
        let q = self.w2s(p);
        let d = vec2(dir.x, dir.y);
        let vertical = d.x == 0.0;
        if style == LABEL_TEXT {
            // Plain text sitting on the wire (left of it when vertical), like KiCad's local labels.
            let fs = sch_font_px(5.0, z);
            if fs < MIN_TEXT_PX {
                return;
            }
            let w = self.ui.text_w(name, fs);
            let gap = fs * 0.2;
            if vertical {
                let cy = if d.y < 0.0 { q.y - gap - w / 2.0 } else { q.y + gap + w / 2.0 };
                self.vtext(name, vec2(q.x - fs * 0.5, cy), fs, c);
            } else {
                let x = if d.x > 0.0 { q.x + gap } else { q.x - gap - w };
                self.ui.text(name, x, q.y - fs * 0.5, fs, c);
            }
            return;
        }
        // A tag pointing at the wire. Labels drawn in this app keep their familiar size;
        // imported ones use KiCad's usual text height.
        let fs = if style == LABEL_FLAG { 12.0 * z / 1.4 } else { sch_font_px(5.0, z) };
        let show_text = fs >= MIN_TEXT_PX;
        let w = if show_text { self.ui.text_w(name, fs) + fs * 0.9 } else { name.len() as f32 * fs * 0.6 + fs * 0.9 };
        let h = fs * 1.35;
        let n = h * 0.45;
        let side = vec2(-d.y, d.x) * (h / 2.0);
        let tip = vec2(q.x, q.y) + d * 2.0;
        let b0 = tip + d * n - side;
        let b1 = tip + d * n + side;
        let e0 = tip + d * (n + w) - side;
        let e1 = tip + d * (n + w) + side;
        let fill = alpha(c, 0.16 * a);
        draw_triangle(tip, b0, b1, fill);
        draw_triangle(b0, e0, e1, fill);
        draw_triangle(b0, e1, b1, fill);
        let lw = if fs < 8.0 { 1.0 } else { 1.2 };
        for (u, v) in [(tip, b0), (tip, b1), (b0, e0), (b1, e1), (e0, e1)] {
            draw_line(u.x, u.y, v.x, v.y, lw, c);
        }
        if show_text {
            if vertical {
                self.vtext(name, tip + d * (n + w / 2.0), fs, c);
            } else {
                let tx = if d.x < 0.0 { tip.x - n - w + fs * 0.45 } else { tip.x + n + fs * 0.4 };
                self.ui.text_b(name, tx, q.y, fs, c);
            }
        }
        draw_circle(q.x, q.y, if fs < 8.0 { 1.4 } else { 2.0 }, c);
    }

    pub fn draw_symbol(&self, c: &Component, part: &PartDef, a: f32, hl: Option<&str>) {
        let t = self.ui.t;
        let z = self.sch_cam.zoom;
        let th = (1.6 * z / 1.4).clamp(1.0, 3.2);
        let lc = alpha(t.sch_line, a);
        let xf = |p: Pt| self.w2s(c.pos + (if c.mirror { p.mirror_x() } else { p }).rot(c.rot));
        let ln = |p0: Pt, p1: Pt| {
            let (s0, s1) = (xf(p0), xf(p1));
            draw_line(s0.x, s0.y, s1.x, s1.y, th, lc);
        };
        let poly = |pts: &[Pt], fill: Option<Color>| {
            let s: Vec<Vec2> = pts.iter().map(|p| xf(*p)).collect();
            if let Some(f) = fill {
                for i in 1..s.len() - 1 {
                    draw_triangle(s[0], s[i], s[i + 1], f);
                }
            }
            for i in 0..s.len() {
                let (p0, p1) = (s[i], s[(i + 1) % s.len()]);
                draw_line(p0.x, p0.y, p1.x, p1.y, th, lc);
            }
        };
        let circ = |cc: Pt, r: f32| {
            let q = xf(cc);
            draw_circle_lines(q.x, q.y, r * z, th, lc);
        };
        let body = alpha(t.sch_body, a);
        let h = part.symbol.half;
        // Pins
        for p in &part.symbol.pins {
            if p.len <= 0.0 {
                continue;
            }
            let end = p.pos - dir_vec(p.dir) * p.len;
            let on = hl.map(|n| self.d.net.pin_net.get(&(c.id, p.num.clone())).map(|x| x == n).unwrap_or(false)).unwrap_or(false);
            let (s0, s1) = (xf(p.pos), xf(end));
            draw_line(s0.x, s0.y, s1.x, s1.y, th, if on { t.accent } else { alpha(t.sch_pin, a) });
        }
        use SymShape::*;
        match part.symbol.shape {
            Resistor => poly(&[pt(-20.0, -6.0), pt(20.0, -6.0), pt(20.0, 6.0), pt(-20.0, 6.0)], Some(body)),
            Fuse => {
                poly(&[pt(-20.0, -6.0), pt(20.0, -6.0), pt(20.0, 6.0), pt(-20.0, 6.0)], Some(body));
                ln(pt(-20.0, 0.0), pt(20.0, 0.0));
            }
            Capacitor | PolarCap => {
                ln(pt(-20.0, 0.0), pt(-3.0, 0.0));
                ln(pt(3.0, 0.0), pt(20.0, 0.0));
                ln(pt(-3.0, -11.0), pt(-3.0, 11.0));
                if part.symbol.shape == PolarCap {
                    for i in 0..6 {
                        let a0 = -0.9 + i as f32 * 0.3;
                        let a1 = a0 + 0.3;
                        ln(pt(14.0 - 11.0 * a0.cos(), 11.0 * a0.sin()), pt(14.0 - 11.0 * a1.cos(), 11.0 * a1.sin()));
                    }
                    ln(pt(-12.0, -10.0), pt(-12.0, -4.0));
                    ln(pt(-15.0, -7.0), pt(-9.0, -7.0));
                } else {
                    ln(pt(3.0, -11.0), pt(3.0, 11.0));
                }
            }
            Inductor => {
                for i in 0..4 {
                    let cx = -15.0 + i as f32 * 10.0;
                    for k in 0..6 {
                        let a0 = std::f32::consts::PI * k as f32 / 6.0;
                        let a1 = std::f32::consts::PI * (k + 1) as f32 / 6.0;
                        ln(pt(cx - 5.0 * a0.cos(), -5.0 * a0.sin()), pt(cx - 5.0 * a1.cos(), -5.0 * a1.sin()));
                    }
                }
            }
            Diode | Led => {
                ln(pt(-20.0, 0.0), pt(-8.0, 0.0));
                ln(pt(8.0, 0.0), pt(20.0, 0.0));
                poly(&[pt(-8.0, -9.0), pt(8.0, 0.0), pt(-8.0, 9.0)], Some(body));
                ln(pt(8.0, -9.0), pt(8.0, 9.0));
                if part.symbol.shape == Led {
                    for o in [0.0, 6.0] {
                        ln(pt(-1.0 + o, -11.0), pt(5.0 + o, -17.0));
                        ln(pt(5.0 + o, -17.0), pt(1.5 + o, -16.5));
                        ln(pt(5.0 + o, -17.0), pt(4.5 + o, -13.5));
                    }
                }
            }
            Crystal => {
                ln(pt(-20.0, 0.0), pt(-10.0, 0.0));
                ln(pt(10.0, 0.0), pt(20.0, 0.0));
                ln(pt(-10.0, -10.0), pt(-10.0, 10.0));
                ln(pt(10.0, -10.0), pt(10.0, 10.0));
                poly(&[pt(-6.0, -12.0), pt(6.0, -12.0), pt(6.0, 12.0), pt(-6.0, 12.0)], Some(body));
            }
            Button => {
                ln(pt(-20.0, 0.0), pt(-12.0, 0.0));
                ln(pt(12.0, 0.0), pt(20.0, 0.0));
                circ(pt(-10.0, 0.0), 2.0);
                circ(pt(10.0, 0.0), 2.0);
                ln(pt(-12.0, -7.0), pt(12.0, -7.0));
                ln(pt(0.0, -7.0), pt(0.0, -14.0));
                ln(pt(-5.0, -14.0), pt(5.0, -14.0));
            }
            Battery => {
                ln(pt(-20.0, 0.0), pt(-4.0, 0.0));
                ln(pt(4.0, 0.0), pt(20.0, 0.0));
                ln(pt(-4.0, -12.0), pt(-4.0, 12.0));
                ln(pt(4.0, -6.0), pt(4.0, 6.0));
                ln(pt(-12.0, -12.0), pt(-12.0, -6.0));
                ln(pt(-15.0, -9.0), pt(-9.0, -9.0));
            }
            Npn | Nmos => {
                circ(pt(3.0, 0.0), 19.0);
                if part.symbol.shape == Npn {
                    ln(pt(-15.0, 0.0), pt(-5.0, 0.0));
                    ln(pt(-5.0, -11.0), pt(-5.0, 11.0));
                    ln(pt(-5.0, -5.0), pt(10.0, -18.0));
                    ln(pt(-5.0, 5.0), pt(10.0, 18.0));
                    poly(&[pt(10.0, 18.0), pt(2.0, 16.0), pt(6.0, 11.0)], Some(lc));
                } else {
                    ln(pt(-15.0, 0.0), pt(-10.0, 0.0));
                    ln(pt(-10.0, -10.0), pt(-10.0, 10.0));
                    for y in [-9.0, 0.0, 9.0] {
                        ln(pt(-5.0, y - 3.5), pt(-5.0, y + 3.5));
                    }
                    ln(pt(-5.0, -9.0), pt(10.0, -9.0));
                    ln(pt(10.0, -9.0), pt(10.0, -18.0));
                    ln(pt(-5.0, 9.0), pt(10.0, 9.0));
                    ln(pt(10.0, 9.0), pt(10.0, 18.0));
                    ln(pt(-5.0, 0.0), pt(10.0, 0.0));
                    ln(pt(10.0, 0.0), pt(10.0, 9.0));
                    poly(&[pt(-5.0, 0.0), pt(1.0, -3.0), pt(1.0, 3.0)], Some(lc));
                }
            }
            Opamp => {
                poly(&[pt(-30.0, -30.0), pt(30.0, 0.0), pt(-30.0, 30.0)], Some(body));
                ln(pt(-25.0, -10.0), pt(-19.0, -10.0));
                ln(pt(-25.0, 10.0), pt(-19.0, 10.0));
                ln(pt(-22.0, 7.0), pt(-22.0, 13.0));
                ln(pt(0.0, -15.0), pt(0.0, -18.0));
                ln(pt(0.0, 15.0), pt(0.0, 18.0));
            }
            Box => {
                poly(&[pt(-h.x, -h.y), pt(h.x, -h.y), pt(h.x, h.y), pt(-h.x, h.y)], Some(body));
                self.draw_pin_texts(c, part, a);
                let s = xf(pt(-h.x + 5.0, -h.y + 5.0));
                draw_circle(s.x, s.y, (1.8 * z / 1.4).max(1.0), alpha(t.sch_pin, a));
            }
            Custom => {
                for g in &part.symbol.gfx {
                    match g {
                        SymGfx::Poly { pts, closed, fill } => {
                            if pts.len() < 2 {
                                continue;
                            }
                            let s: Vec<Vec2> = pts.iter().map(|p| xf(*p)).collect();
                            if *fill > 0 && pts.len() >= 3 {
                                let fc = if *fill == 1 { body } else { lc };
                                for tri in triangulate(pts) {
                                    draw_triangle(s[tri[0]], s[tri[1]], s[tri[2]], fc);
                                }
                            }
                            for i in 0..s.len() - 1 {
                                draw_line(s[i].x, s[i].y, s[i + 1].x, s[i + 1].y, th, lc);
                            }
                            if *closed {
                                let (p0, p1) = (s[s.len() - 1], s[0]);
                                draw_line(p0.x, p0.y, p1.x, p1.y, th, lc);
                            }
                        }
                        SymGfx::Circle { c: cc, r, fill } => {
                            let q = xf(*cc);
                            if *fill > 0 {
                                draw_circle(q.x, q.y, r * z, if *fill == 1 { body } else { lc });
                            }
                            draw_circle_lines(q.x, q.y, r * z, th, lc);
                        }
                        SymGfx::Text { p, text, size } => {
                            if z > 0.45 {
                                let q = xf(*p);
                                let fs = sch_font_px(*size, z);
                                if fs >= MIN_TEXT_PX {
                                    self.ui.text_c(text, q.x, q.y, fs.min(60.0), alpha(t.sch_text, a));
                                }
                            }
                        }
                    }
                }
                self.draw_pin_texts(c, part, a);
            }
            Ground => {
                ln(pt(0.0, 0.0), pt(0.0, 6.0));
                ln(pt(-9.0, 6.0), pt(9.0, 6.0));
                ln(pt(-5.5, 10.0), pt(5.5, 10.0));
                ln(pt(-2.0, 14.0), pt(2.0, 14.0));
            }
            Supply => {
                ln(pt(0.0, 0.0), pt(0.0, -8.0));
                ln(pt(-8.0, -8.0), pt(8.0, -8.0));
            }
        }
        // Texts
        let fs = (11.0 * z / 1.4).clamp(7.0, 22.0);
        if c.ref_at.is_some() || c.val_at.is_some() {
            // Positions, sizes and directions carried over from an imported drawing, drawn
            // at their true size so they keep clear of the symbol as in the original.
            let fs = sch_font_px(if c.text_size > 0.0 { c.text_size } else { 5.0 }, z);
            if fs < MIN_TEXT_PX {
                return;
            }
            if let Some(o) = c.ref_at {
                if c.hide_texts & 1 == 0 && !part.power_port {
                    let q = self.w2s(c.pos + o);
                    self.sch_text(&c.shown_designator(), q, fs, alpha(if c.designator.ends_with('?') { t.warn } else { t.sch_text }, a), c.hide_texts & TEXT_REF_VERT != 0);
                }
            }
            if let Some(o) = c.val_at {
                if c.hide_texts & 2 == 0 {
                    let q = self.w2s(c.pos + o);
                    self.sch_text(&c.value, q, fs, alpha(if part.power_port { t.sch_text } else { t.text2 }, a), c.hide_texts & TEXT_VAL_VERT != 0);
                }
            }
            return;
        }
        if part.power_port {
            if part.symbol.shape == Supply && z > 0.4 {
                let q = xf(pt(0.0, -15.0));
                self.ui.text_c(&c.value, q.x, q.y, fs, alpha(t.sch_text, a));
            } else if z > 0.4 {
                let q = xf(pt(0.0, 22.0));
                self.ui.text_c(&c.value, q.x, q.y, fs * 0.85, alpha(t.text3, a));
            }
            return;
        }
        if z < 0.35 {
            return;
        }
        let mut b = Bx::empty();
        for q in [pt(-h.x, -h.y), pt(h.x, h.y)] {
            b.add_pt(c.pos + (if c.mirror { q.mirror_x() } else { q }).rot(c.rot));
        }
        let (dp, vp) = if part.symbol.shape == SymShape::Box {
            (pt(b.min.x, b.min.y - 8.0), pt(b.min.x, b.max.y + 8.0))
        } else if c.rot % 2 == 1 {
            (pt(b.max.x + 6.0, c.pos.y - 5.0), pt(b.max.x + 6.0, c.pos.y + 7.0))
        } else {
            (pt(c.pos.x - (b.w() / 2.0), b.min.y - 7.0), pt(c.pos.x - (b.w() / 2.0), b.max.y + 8.0))
        };
        let dq = self.w2s(dp);
        let vq = self.w2s(vp);
        self.ui.text_b(&c.shown_designator(), dq.x, dq.y, fs, alpha(if c.designator.ends_with('?') { t.warn } else { t.sch_text }, a));
        self.ui.text(&c.value, vq.x, vq.y, fs, alpha(t.text2, a));
    }

    /// Pin names (inside the body, or beside the pin) and pin numbers, honouring the
    /// symbol's PIN_TEXT_* flags. Pins with zero length are hidden pins and get no text.
    fn draw_pin_texts(&self, c: &Component, part: &PartDef, a: f32) {
        let t = self.ui.t;
        let z = self.sch_cam.zoom;
        let flags = part.symbol.pin_text;
        let xf = |p: Pt| self.w2s(c.pos + (if c.mirror { p.mirror_x() } else { p }).rot(c.rot));
        // Pin names are about 5 units tall (KiCad's usual 1.27 mm), numbers a little smaller.
        let fs = (9.5 * z / 1.4).min(18.0);
        let ns = fs * 0.85;
        // Pin texts crowd together on chips, so they wait for a slightly closer zoom.
        if ns < 5.0 {
            return;
        }
        let name_c = alpha(t.sch_text, a * 0.85);
        let num_c = alpha(t.sch_pin, a);
        for p in &part.symbol.pins {
            if p.len <= 0.0 {
                continue;
            }
            // wd: 0 = pin points left (on the left edge), 2 = right, 1 = up (top edge), 3 = down.
            let wd = sch_pin_dir(c, p);
            // Imported symbols turn the text of top and bottom pins upright as KiCad does;
            // the app's own compact symbols keep short names level.
            let vertical = wd % 2 == 1 && part.symbol.shape == SymShape::Custom;
            let show_name = flags & PIN_TEXT_HIDE_NAMES == 0 && !p.name.is_empty();
            let show_num = flags & PIN_TEXT_HIDE_NUMS == 0;
            let mid = xf(p.pos - dir_vec(p.dir) * (p.len * 0.5));
            let outside = flags & PIN_TEXT_NAMES_OUTSIDE != 0;
            if show_name {
                let tw = self.ui.text_w(&p.name, fs);
                if outside {
                    if vertical {
                        self.vtext(&p.name, vec2(mid.x - fs * 0.6, mid.y), fs, name_c);
                    } else {
                        self.ui.text(&p.name, mid.x - tw / 2.0, mid.y - fs * 0.75, fs, name_c);
                    }
                } else {
                    // Inside the body, starting just past the pin's inner end.
                    let inner = xf(p.pos - dir_vec(p.dir) * (p.len + 3.0));
                    match (wd, vertical) {
                        (0, _) => self.ui.text(&p.name, inner.x - tw, inner.y, fs, name_c),
                        (2, _) => self.ui.text(&p.name, inner.x, inner.y, fs, name_c),
                        (1, true) => self.vtext(&p.name, vec2(inner.x, inner.y + tw / 2.0), fs, name_c),
                        (_, true) => self.vtext(&p.name, vec2(inner.x, inner.y - tw / 2.0), fs, name_c),
                        (1, false) => self.ui.text(&p.name, inner.x - tw / 2.0, inner.y + fs * 0.4, fs, name_c),
                        _ => self.ui.text(&p.name, inner.x - tw / 2.0, inner.y - fs * 0.4, fs, name_c),
                    }
                }
            }
            if show_num {
                let nw = self.ui.text_w(&p.num, ns);
                let below = outside && show_name;
                if vertical {
                    let x = if below { mid.x + ns * 0.6 } else { mid.x - ns * 0.6 };
                    self.vtext(&p.num, vec2(x, mid.y), ns, num_c);
                } else if wd % 2 == 1 {
                    self.ui.text(&p.num, mid.x + 3.0, mid.y, ns, num_c);
                } else {
                    let y = if below { mid.y + ns * 0.75 } else { mid.y - ns * 0.75 };
                    self.ui.text(&p.num, mid.x - nw / 2.0, y, ns, num_c);
                }
            }
        }
    }
}
