//! Interactive 3D view of the assembled board.

use super::app::*;
use super::icons::Icon;
use super::kit::*;
use crate::engine::geom::*;
use crate::engine::library::footprint_for;
use crate::engine::model::*;
use crate::engine::netlist::fp_xform;
use macroquad::models::{Mesh, Vertex};
use macroquad::prelude::*;

pub const MASKS: [(&str, [u8; 3]); 6] = [("Green", [22, 110, 64]), ("Black", [24, 26, 28]), ("Blue", [24, 70, 150]), ("Red", [150, 30, 36]), ("White", [228, 228, 222]), ("Purple", [90, 44, 130])];

struct Batch {
    v: Vec<Vertex>,
    i: Vec<u16>,
}

impl Batch {
    fn new() -> Batch {
        Batch { v: vec![], i: vec![] }
    }
    fn flush(&mut self) {
        if !self.i.is_empty() {
            draw_mesh(&Mesh { vertices: std::mem::take(&mut self.v), indices: std::mem::take(&mut self.i), texture: None });
        }
    }
    fn ensure(&mut self, n: usize) {
        if self.v.len() + n > 60000 {
            self.flush();
        }
    }
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: Color) {
        self.ensure(4);
        let n = (b - a).cross(c - a).normalize_or_zero();
        let col = shade(col, n);
        let base = self.v.len() as u16;
        for p in [a, b, c, d] {
            self.v.push(Vertex::new(p.x, p.y, p.z, 0.0, 0.0, col));
        }
        self.i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, col: Color) {
        self.ensure(3);
        let n = (b - a).cross(c - a).normalize_or_zero();
        let col = shade(col, n);
        let base = self.v.len() as u16;
        for p in [a, b, c] {
            self.v.push(Vertex::new(p.x, p.y, p.z, 0.0, 0.0, col));
        }
        self.i.extend_from_slice(&[base, base + 1, base + 2]);
    }
    fn cuboid(&mut self, min: Vec3, max: Vec3, col: Color) {
        let (x0, y0, z0, x1, y1, z1) = (min.x, min.y, min.z, max.x, max.y, max.z);
        self.quad(vec3(x0, y1, z0), vec3(x0, y1, z1), vec3(x1, y1, z1), vec3(x1, y1, z0), col);
        self.quad(vec3(x0, y0, z0), vec3(x1, y0, z0), vec3(x1, y0, z1), vec3(x0, y0, z1), col);
        self.quad(vec3(x0, y0, z1), vec3(x1, y0, z1), vec3(x1, y1, z1), vec3(x0, y1, z1), col);
        self.quad(vec3(x0, y0, z0), vec3(x0, y1, z0), vec3(x1, y1, z0), vec3(x1, y0, z0), col);
        self.quad(vec3(x1, y0, z0), vec3(x1, y1, z0), vec3(x1, y1, z1), vec3(x1, y0, z1), col);
        self.quad(vec3(x0, y0, z0), vec3(x0, y0, z1), vec3(x0, y1, z1), vec3(x0, y1, z0), col);
    }
    fn cylinder(&mut self, c: Vec3, r: f32, h: f32, col: Color, horizontal_x: bool) {
        let n = 18;
        for k in 0..n {
            let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
            if horizontal_x {
                let p = |a: f32, x: f32| vec3(c.x + x, c.y + a.sin() * r, c.z + a.cos() * r);
                self.quad(p(a0, -h / 2.0), p(a0, h / 2.0), p(a1, h / 2.0), p(a1, -h / 2.0), col);
                self.tri(vec3(c.x + h / 2.0, c.y, c.z), p(a1, h / 2.0), p(a0, h / 2.0), col);
                self.tri(vec3(c.x - h / 2.0, c.y, c.z), p(a0, -h / 2.0), p(a1, -h / 2.0), col);
            } else {
                let p = |a: f32, y: f32| vec3(c.x + a.cos() * r, c.y + y, c.z + a.sin() * r);
                self.quad(p(a0, 0.0), p(a0, h), p(a1, h), p(a1, 0.0), col);
                self.tri(vec3(c.x, c.y + h, c.z), p(a1, h), p(a0, h), col);
            }
        }
    }
}

fn shade(c: Color, n: Vec3) -> Color {
    let l = vec3(0.35, 0.85, 0.4).normalize();
    let k = 0.5 + 0.5 * n.dot(l).abs().max(n.dot(l));
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgba(c[0], c[1], c[2], 255)
}

impl App {
    fn cam3d(&self, vp: Rect) -> Camera3D {
        let bb = self.doc.board.outline_box();
        let c = if bb.is_empty() { pt(0.0, 0.0) } else { bb.center() };
        let target = vec3(c.x, 0.0, c.y);
        let d = self.d3.dist;
        let pos = target + vec3(self.d3.pitch.cos() * self.d3.yaw.sin(), self.d3.pitch.sin(), self.d3.pitch.cos() * self.d3.yaw.cos()) * d;
        Camera3D { position: pos, target, up: vec3(0.0, 1.0, 0.0), fovy: 40f32.to_radians(), aspect: Some(vp.w / vp.h.max(1.0)), viewport: Some((vp.x as i32, (screen_height() - vp.y - vp.h) as i32, vp.w as i32, vp.h as i32)), ..Default::default() }
    }

    fn project(&self, cam: &Camera3D, vp: Rect, p: Vec3) -> Option<Vec2> {
        let m = cam.matrix();
        let c = m * vec4(p.x, p.y, p.z, 1.0);
        if c.w <= 0.0 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(vec2(vp.x + (n.x + 1.0) / 2.0 * vp.w, vp.y + (1.0 - n.y) / 2.0 * vp.h))
    }

    pub fn draw_3d(&mut self) {
        let t = self.ui.t;
        let panel_w = 290.0;
        let vp = Rect::new(self.canvas.x, self.canvas.y, self.canvas.w - panel_w, self.canvas.h);
        let pr = Rect::new(vp.x + vp.w, vp.y, panel_w, vp.h);
        // background gradient
        let top = if t.dark { hex(0x1C2128) } else { hex(0xE9EDF1) };
        let bot = if t.dark { hex(0x0D0F12) } else { hex(0xC9D0D8) };
        for i in 0..24 {
            let f = i as f32 / 24.0;
            draw_rectangle(vp.x, vp.y + vp.h * f, vp.w, vp.h / 24.0 + 1.0, mix(top, bot, f));
        }
        // input
        let inp = self.ui.inp.clone();
        let inside = vp.contains(inp.mouse) && self.ui.free();
        if inside && inp.pressed[0] {
            self.d3.drag = Some((inp.mouse, self.d3.yaw, self.d3.pitch));
        }
        if let Some((m0, y0, p0)) = self.d3.drag {
            if inp.down[0] {
                let d = inp.mouse - m0;
                self.d3.yaw = y0 - d.x * 0.008;
                self.d3.pitch = (p0 + d.y * 0.008).clamp(-1.5, 1.5);
            } else {
                self.d3.drag = None;
            }
        }
        if inside && inp.wheel != 0.0 {
            self.d3.dist = (self.d3.dist * if inp.wheel > 0.0 { 0.88 } else { 1.12 }).clamp(8.0, 600.0);
        }
        let cam = self.cam3d(vp);
        set_camera(&cam);
        let mut b = Batch::new();
        let th = self.doc.board.thickness;
        let mask = rgb(MASKS.get(self.d3.mask).map(|m| m.1).unwrap_or(self.doc.board.mask_color));
        let ex = self.d3.explode;
        let poly = self.doc.board.outline.clone();
        if poly.len() >= 3 {
            let tris = triangulate(&poly);
            let ccw = poly_area(&poly) > 0.0;
            for tri in &tris {
                let p = |i: usize, y: f32| vec3(poly[i].x, y, poly[i].y);
                let (a, bb, c) = if ccw { (tri[0], tri[2], tri[1]) } else { (tri[0], tri[1], tri[2]) };
                b.tri(p(a, th), p(bb, th), p(c, th), mask);
                b.tri(p(a, 0.0), p(c, 0.0), p(bb, 0.0), mask);
            }
            let fr4 = hex(0xC9B27C);
            for i in 0..poly.len() {
                let (p0, p1) = (poly[i], poly[(i + 1) % poly.len()]);
                b.quad(vec3(p0.x, 0.0, p0.y), vec3(p1.x, 0.0, p1.y), vec3(p1.x, th, p1.y), vec3(p0.x, th, p0.y), fr4);
            }
        }
        // Copper under mask, exposed pads, silkscreen
        let lift = ex * 2.0;
        let cu_col = mix(mask, WHITE, 0.18);
        for tr in &self.doc.board.tracks {
            let (y, show) = if tr.layer == Layer::TopCu { (th + 0.02 + lift, self.d3.top) } else if tr.layer == Layer::BotCu { (-0.02 - lift, self.d3.bottom) } else { continue };
            if !show {
                continue;
            }
            let d = tr.b - tr.a;
            let l = d.len().max(1e-4);
            let n = pt(-d.y / l, d.x / l) * (tr.width / 2.0);
            let q = |p: Pt| vec3(p.x, y, p.y);
            let (a0, a1, b0, b1) = (tr.a + n, tr.a - n, tr.b - n, tr.b + n);
            if y > 0.0 {
                b.quad(q(a0), q(b1), q(b0), q(a1), cu_col);
            } else {
                b.quad(q(a0), q(a1), q(b0), q(b1), cu_col);
            }
        }
        for po in &self.doc.board.pours {
            let (y, show) = if po.layer == Layer::TopCu { (th + 0.015 + lift, self.d3.top) } else if po.layer == Layer::BotCu { (-0.015 - lift, self.d3.bottom) } else { continue };
            if !show {
                continue;
            }
            for tri in triangulate(&po.poly) {
                let p = |i: usize| vec3(po.poly[i].x, y, po.poly[i].y);
                b.tri(p(tri[0]), p(tri[2]), p(tri[1]), mix(mask, WHITE, 0.1));
            }
        }
        let gold = hex(0xD8B25A);
        for pad in &self.d.cu().pads.clone() {
            for (y, show, on) in [(th + 0.03 + lift, self.d3.top, pad.on(Layer::TopCu)), (-0.03 - lift, self.d3.bottom, pad.on(Layer::BotCu))] {
                if !show || !on {
                    continue;
                }
                let h = pad.size * 0.5;
                let q = |x: f32, z: f32| vec3(x, y, z);
                if y > 0.0 {
                    b.quad(q(pad.pos.x - h.x, pad.pos.y - h.y), q(pad.pos.x - h.x, pad.pos.y + h.y), q(pad.pos.x + h.x, pad.pos.y + h.y), q(pad.pos.x + h.x, pad.pos.y - h.y), gold);
                } else {
                    b.quad(q(pad.pos.x - h.x, pad.pos.y - h.y), q(pad.pos.x + h.x, pad.pos.y - h.y), q(pad.pos.x + h.x, pad.pos.y + h.y), q(pad.pos.x - h.x, pad.pos.y + h.y), gold);
                }
            }
        }
        for v in &self.doc.board.vias {
            for y in [th + 0.025 + lift, -0.025 - lift] {
                let r = v.dia / 2.0;
                let q = |x: f32, z: f32| vec3(x, y, z);
                b.quad(q(v.pos.x - r, v.pos.y - r), q(v.pos.x - r, v.pos.y + r), q(v.pos.x + r, v.pos.y + r), q(v.pos.x + r, v.pos.y - r), cu_col);
            }
        }
        let silk = if self.d3.mask == 4 { hex(0x202020) } else { hex(0xF2F2EC) };
        let mut heights: Vec<(String, f32, Vec3)> = vec![];
        let comps: Vec<Component> = self.doc.components.iter().filter(|c| c.pcb.is_some()).cloned().collect();
        for c in &comps {
            let pl = c.pcb.as_ref().unwrap();
            let Some(part) = self.part(&c.part).cloned() else { continue };
            if self.d3.silk {
                if let Some(fp) = footprint_for(&part, &c.footprint) {
                    let y = if pl.bottom { -0.04 - lift } else { th + 0.04 + lift };
                    for (a, bb) in &fp.silk {
                        let (a, bb) = (fp_xform(pl, *a), fp_xform(pl, *bb));
                        let d = bb - a;
                        let l = d.len().max(1e-4);
                        let n = pt(-d.y / l, d.x / l) * 0.08;
                        let q = |p: Pt| vec3(p.x, y, p.y);
                        if y > 0.0 {
                            b.quad(q(a + n), q(bb + n), q(bb - n), q(a - n), silk);
                        } else {
                            b.quad(q(a + n), q(a - n), q(bb - n), q(bb + n), silk);
                        }
                    }
                }
            }
            if !self.d3.parts || (pl.bottom && !self.d3.bottom) || (!pl.bottom && !self.d3.top) {
                continue;
            }
            let Some(m) = part.model.clone() else { continue };
            let two_smd = part.symbol.pins.len() == 2 && part.mount == Mount::Smd;
            let (mut w, mut l) = if two_smd { (m.size[1], m.size[0]) } else { (m.size[0], m.size[1]) };
            if pl.rot % 2 == 1 {
                std::mem::swap(&mut w, &mut l);
            }
            let hgt = m.size[2];
            let off = ex * 10.0;
            let (y0, y1) = if pl.bottom { (-hgt - off, -off) } else { (th + off, th + hgt + off) };
            let cx = pl.pos.x;
            let cz = pl.pos.y;
            let col = rgb(m.color);
            let hov = self.d3.hover == Some(c.id) || self.sel.contains(&Sel::Comp(c.id));
            let col = if hov { mix(col, t.accent, 0.45) } else { col };
            match m.kind {
                BodyKind::Chip => {
                    let cap = (w * 0.18).min(0.5);
                    let horiz = w >= l;
                    if horiz {
                        b.cuboid(vec3(cx - w / 2.0 + cap, y0, cz - l / 2.0), vec3(cx + w / 2.0 - cap, y1, cz + l / 2.0), col);
                        b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0), vec3(cx - w / 2.0 + cap, y1, cz + l / 2.0), hex(0xC9CCD0));
                        b.cuboid(vec3(cx + w / 2.0 - cap, y0, cz - l / 2.0), vec3(cx + w / 2.0, y1, cz + l / 2.0), hex(0xC9CCD0));
                    } else {
                        b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0 + cap), vec3(cx + w / 2.0, y1, cz + l / 2.0 - cap), col);
                        b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0), vec3(cx + w / 2.0, y1, cz - l / 2.0 + cap), hex(0xC9CCD0));
                        b.cuboid(vec3(cx - w / 2.0, y0, cz + l / 2.0 - cap), vec3(cx + w / 2.0, y1, cz + l / 2.0), hex(0xC9CCD0));
                    }
                }
                BodyKind::Cylinder => {
                    if part.id == "res-axial" {
                        let horiz = pl.rot % 2 == 0;
                        if horiz {
                            b.cylinder(vec3(cx, y0 + 1.2, cz), 1.2, 6.3, col, true);
                        } else {
                            b.cuboid(vec3(cx - 1.2, y0, cz - 3.1), vec3(cx + 1.2, y0 + 2.4, cz + 3.1), col);
                        }
                    } else {
                        b.cylinder(vec3(cx, y0, cz), w / 2.0, hgt, col, false);
                    }
                }
                BodyKind::Led => {
                    if part.mount == Mount::Tht {
                        b.cylinder(vec3(cx, y0, cz), w / 2.0, hgt - w / 2.0, alpha(col, 0.92), false);
                        b.cylinder(vec3(cx, y0 + hgt - w / 2.0, cz), w / 2.0 * 0.8, w / 2.0, mix(col, WHITE, 0.2), false);
                    } else {
                        b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0), vec3(cx + w / 2.0, y0 + hgt * 0.5, cz + l / 2.0), hex(0xEDEDE6));
                        b.cuboid(vec3(cx - w / 2.0 * 0.8, y0 + hgt * 0.5, cz - l / 2.0 * 0.8), vec3(cx + w / 2.0 * 0.8, y1, cz + l / 2.0 * 0.8), mix(col, WHITE, 0.15));
                    }
                }
                BodyKind::Header => {
                    b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0), vec3(cx + w / 2.0, y0 + 2.5, cz + l / 2.0), col);
                    if let Some(fp) = footprint_for(&part, &c.footprint) {
                        for p in &fp.pads {
                            let q = fp_xform(pl, p.pos);
                            b.cuboid(vec3(q.x - 0.32, y0, q.y - 0.32), vec3(q.x + 0.32, y1, q.y + 0.32), gold);
                        }
                    }
                }
                BodyKind::Block => {
                    b.cuboid(vec3(cx - w / 2.0, y0, cz - l / 2.0), vec3(cx + w / 2.0, y1, cz + l / 2.0), col);
                    // pin-1 dot
                    if c.designator.starts_with('U') {
                        let (sx, sz) = (cx - w / 2.0 + 0.8, cz - l / 2.0 + 0.8);
                        let y = if pl.bottom { y0 - 0.01 } else { y1 + 0.01 };
                        b.quad(vec3(sx - 0.3, y, sz - 0.3), vec3(sx - 0.3, y, sz + 0.3), vec3(sx + 0.3, y, sz + 0.3), vec3(sx + 0.3, y, sz - 0.3), hex(0x5A5A5E));
                    }
                }
            }
            heights.push((c.designator.clone(), hgt, vec3(cx, if pl.bottom { y0 } else { y1 }, cz)));
        }
        b.flush();
        set_default_camera();
        // Hover picking by projected centre.
        self.d3.hover = None;
        if inside && self.d3.drag.is_none() {
            let mut best = 26.0;
            for c in &comps {
                let pl = c.pcb.as_ref().unwrap();
                if let Some(s) = self.project(&cam, vp, vec3(pl.pos.x, th + 1.0, pl.pos.y)) {
                    let d = (s - inp.mouse).length();
                    if d < best {
                        best = d;
                        self.d3.hover = Some(c.id);
                    }
                }
            }
            if let Some(id) = self.d3.hover {
                if let Some(c) = self.doc.comp(id) {
                    let h = heights.iter().find(|x| x.0 == c.designator).map(|x| x.1).unwrap_or(0.0);
                    let pn = self.part(&c.part).map(|p| p.name.clone()).unwrap_or_default();
                    self.ui.tooltip(&format!("3d{}", id), &format!("{} · {}", c.designator, c.value), &format!("{}\nHeight above board: {:.1} mm. Click to select.", pn, h), "");
                    if inp.pressed[0] {
                        self.sel = vec![Sel::Comp(id)];
                    }
                }
            }
        }
        // View cube hint
        self.ui.text("Drag to orbit · scroll to zoom", vp.x + 14.0, vp.y + vp.h - 16.0, 12.0, t.text3);
        // Panel
        self.ui.rect(pr, t.panel);
        self.ui.vline(pr.x + 0.5, pr.y, pr.y + pr.h, t.line);
        let x = pr.x + 16.0;
        let w = pr.w - 32.0;
        let mut y = pr.y + 16.0;
        self.ui.text_b("3D view", x, y + 6.0, 16.0, t.text);
        y += 30.0;
        self.ui.section(x, y, w, "Solder mask colour");
        y += 14.0;
        for (i, (name, c)) in MASKS.iter().enumerate() {
            let b = Rect::new(x + (i % 3) as f32 * (w / 3.0), y + (i / 3) as f32 * 34.0, w / 3.0 - 6.0, 28.0);
            let on = self.d3.mask == i;
            self.ui.rrect(b, 6.0, if on { t.raised } else { t.panel2 });
            self.ui.rrect_line(b, 6.0, 1.0, if on { t.accent } else { t.line });
            draw_circle(b.x + 13.0, b.y + 14.0, 6.0, rgb(*c));
            self.ui.text(name, b.x + 24.0, b.y + 14.0, 12.0, t.text);
            if self.ui.clicked(b) {
                self.d3.mask = i;
                let col = *c;
                self.edit("Change board colour", |a| a.doc.board.mask_color = col);
            }
        }
        y += 76.0;
        self.ui.section(x, y, w, "Show");
        y += 10.0;
        let mut v = self.d3.parts;
        if self.ui.checkbox(Rect::new(x, y, w, 26.0), "Components", &mut v) {
            self.d3.parts = v;
        }
        y += 28.0;
        let mut v = self.d3.top;
        if self.ui.checkbox(Rect::new(x, y, w, 26.0), "Top side", &mut v) {
            self.d3.top = v;
        }
        y += 28.0;
        let mut v = self.d3.bottom;
        if self.ui.checkbox(Rect::new(x, y, w, 26.0), "Bottom side", &mut v) {
            self.d3.bottom = v;
        }
        y += 28.0;
        let mut v = self.d3.silk;
        if self.ui.checkbox(Rect::new(x, y, w, 26.0), "Silkscreen", &mut v) {
            self.d3.silk = v;
        }
        y += 38.0;
        self.ui.section(x, y, w, "Exploded view");
        y += 14.0;
        let sr = Rect::new(x, y, w, 24.0);
        self.ui.rrect(Rect::new(sr.x, sr.y + 10.0, sr.w, 4.0), 2.0, t.line);
        self.ui.rrect(Rect::new(sr.x, sr.y + 10.0, sr.w * self.d3.explode, 4.0), 2.0, t.accent);
        draw_circle(sr.x + sr.w * self.d3.explode, sr.y + 12.0, 7.0, t.accent);
        if self.ui.hover(sr) && inp.down[0] {
            self.d3.explode = ((inp.mouse.x - sr.x) / sr.w).clamp(0.0, 1.0);
        }
        y += 36.0;
        self.ui.section(x, y, w, "Views");
        y += 12.0;
        let bw = (w - 12.0) / 4.0;
        for (i, (label, yaw, pitch)) in [("Iso", -0.7f32, 0.75f32), ("Top", 0.0, 1.5), ("Front", 0.0, 0.05), ("Bottom", 0.0, -1.5)].iter().enumerate() {
            if self.ui.button(&format!("v3{}", i), Rect::new(x + i as f32 * (bw + 4.0), y, bw, 28.0), label, false) {
                self.d3.yaw = *yaw;
                self.d3.pitch = *pitch;
            }
        }
        y += 44.0;
        self.ui.section(x, y, w, "Mechanical");
        y += 16.0;
        let tallest = heights.iter().cloned().fold(None::<(String, f32)>, |acc, h| match acc {
            Some(a) if a.1 >= h.1 => Some(a),
            _ => Some((h.0, h.1)),
        });
        let bb = self.doc.board.outline_box();
        let lines = vec![
            format!("Board {:.1} × {:.1} × {:.1} mm", bb.w(), bb.h(), th),
            match &tallest {
                Some((d, h)) => format!("Tallest part {} at {:.1} mm", d, h),
                None => "No parts placed".into(),
            },
            format!("Assembly height {:.1} mm", th + tallest.as_ref().map(|x| x.1).unwrap_or(0.0)),
        ];
        for l in lines {
            self.ui.text(&l, x, y + 6.0, 12.0, t.text2);
            y += 20.0;
        }
        y += 12.0;
        if self.ui.button("step", Rect::new(x, y, w, 30.0), "Export STEP model", true) {
            self.run("mfg.step");
        }
        y += 36.0;
        if self.ui.button("obj", Rect::new(x, y, w, 30.0), "Export OBJ mesh", false) {
            self.run("mfg.obj");
        }
        let _ = Icon::Cube;
    }
}
