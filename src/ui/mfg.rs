//! Guided manufacturing: readiness checks, fabrication profiles, file preview, BOM and export.

use super::app::*;
use super::icons::{self, Icon};
use super::kit::*;
use crate::engine::export::{self, PrimKind};
use crate::engine::geom::*;
use crate::engine::model::*;
use macroquad::prelude::*;

impl App {
    fn draw_prims(&self, prims: &[export::Prim], dark: Color, clear: Color) {
        let z = self.pcb_cam.zoom;
        for p in prims {
            let c = if p.dark { dark } else { clear };
            match &p.kind {
                PrimKind::Line { a, b, w } => seg(self.w2s(*a), self.w2s(*b), (w * z).max(1.0), c),
                PrimKind::Flash { pos, size, shape } => self.draw_pad_s(*pos, *size, *shape, 0.0, c),
                PrimKind::Region(poly) => {
                    let pts: Vec<Vec2> = poly.iter().map(|q| self.w2s(*q)).collect();
                    super::pcb::fill_poly_screen(&pts, c);
                }
            }
        }
    }

    pub fn draw_mfg(&mut self) {
        let t = self.ui.t;
        let side_w = 340.0;
        let side = Rect::new(self.canvas.x, self.canvas.y, side_w, self.canvas.h);
        let main = Rect::new(self.canvas.x + side_w, self.canvas.y, self.canvas.w - side_w, self.canvas.h);
        self.ui.rect(side, t.panel);
        self.ui.vline(side.x + side.w - 0.5, side.y, side.y + side.h, t.line);
        // --- left: guided steps
        let x = side.x + 18.0;
        let w = side.w - 36.0;
        let ready = std::mem::take(&mut self.d.ready);
        let ok_all = ready.iter().all(|r| r.ok);
        let content_h = 260.0 + ready.len() as f32 * 54.0 + 260.0 + self.export_result.as_ref().map(|r| r.1.len() as f32 * 18.0).unwrap_or(0.0);
        let off = self.ui.scroll_area("mfg.side", side, content_h);
        self.ui.clip(side);
        let mut y = side.y + 18.0 - off;
        self.ui.text_b("Prepare for manufacturing", x, y + 6.0, 16.0, t.text);
        y += 26.0;
        y += self.ui.para("Work down this list. Everything green means a factory can make and assemble your board.", x, y, w, 12.0, t.text3) + 10.0;
        self.ui.section(x, y, w, "1 · Readiness");
        y += 14.0;
        for item in &ready {
            let col = if item.ok { t.ok } else { t.warn };
            if item.ok {
                icons::draw(Icon::Check, vec2(x + 8.0, y + 10.0), 6.0, col);
            } else {
                draw_circle(x + 8.0, y + 10.0, 5.0, col);
            }
            self.ui.text(&item.name, x + 22.0, y + 10.0, 13.0, t.text);
            self.ui.text(&item.detail, x + 22.0, y + 27.0, 11.5, t.text3);
            let rr = Rect::new(x - 4.0, y, w + 8.0, 40.0);
            if !item.ok && self.ui.hover(rr) {
                self.ui.tooltip(&item.name, &item.name, &item.fix, "");
            }
            y += 44.0;
        }
        y += 6.0;
        self.ui.section(x, y, w, "2 · Factory profile");
        y += 14.0;
        let profiles = fab_profiles();
        for (i, p) in profiles.iter().enumerate() {
            let rr = Rect::new(x - 4.0, y, w + 8.0, 40.0);
            let on = self.doc.fab_profile == i;
            if on {
                self.ui.rrect(rr, 6.0, alpha(t.accent, 0.12));
                self.ui.rrect_line(rr, 6.0, 1.0, alpha(t.accent, 0.6));
            } else if self.ui.hover(rr) {
                self.ui.rrect(rr, 6.0, t.hover);
            }
            draw_circle_lines(x + 8.0, y + 20.0, 6.0, 1.5, if on { t.accent } else { t.text3 });
            if on {
                draw_circle(x + 8.0, y + 20.0, 3.0, t.accent);
            }
            self.ui.text(&p.name, x + 22.0, y + 13.0, 13.0, t.text);
            self.ui.text(&format!("track {:.2} · gap {:.2} · drill {:.2} mm · up to {} layers", p.min_track, p.min_space, p.min_drill, p.max_layers), x + 22.0, y + 29.0, 11.0, t.text3);
            if self.ui.clicked(rr) && !on {
                self.edit("Choose factory profile", |a| a.doc.fab_profile = i);
            }
            y += 44.0;
        }
        y += 8.0;
        self.ui.section(x, y, w, "3 · Export");
        y += 14.0;
        let label = if ok_all { "Export manufacturing files" } else { "Export anyway" };
        self.ui.anchor("mfg.export", Rect::new(x, y, w, 34.0));
        if self.ui.button("mfg.exp", Rect::new(x, y, w, 34.0), label, ok_all) {
            self.run("mfg.export");
        }
        y += 42.0;
        if !ok_all {
            y += self.ui.para("Some checks are not green yet. You can still export to preview, but fix them before ordering.", x, y, w, 11.5, t.warn) + 6.0;
        }
        if let Some((dir, files)) = self.export_result.clone() {
            self.ui.text_b("Saved to", x, y + 8.0, 12.0, t.text2);
            y += 18.0;
            y += self.ui.para(&dir.display().to_string(), x, y, w, 11.0, t.text3) + 4.0;
            for (n, sz) in files {
                self.ui.text(&n, x, y + 8.0, 11.5, t.text);
                self.ui.text_r(&format!("{:.1} KB", sz as f32 / 1024.0), x + w, y + 8.0, 11.0, t.text3);
                y += 18.0;
            }
        }
        self.ui.unclip();
        self.d.ready = ready;
        // --- right: preview tabs
        self.ui.rect(main, t.pcb_bg);
        let tabs = ["Board preview", "Bill of materials", "Pick & place"];
        if let Some(i) = self.ui.segmented(Rect::new(main.x + 16.0, main.y + 12.0, 420.0, 30.0), &tabs, self.mfg_tab) {
            self.mfg_tab = i;
        }
        let body = Rect::new(main.x, main.y + 54.0, main.w, main.h - 54.0);
        match self.mfg_tab {
            0 => self.mfg_preview(body),
            1 => self.mfg_bom(body),
            _ => self.mfg_pnp(body),
        }
    }

    fn mfg_preview(&mut self, r: Rect) {
        let t = self.ui.t;
        let toggles = [(Layer::TopCu, "Top copper"), (Layer::BotCu, "Bottom copper"), (Layer::TopMask, "Mask openings"), (Layer::TopSilk, "Silkscreen"), (Layer::Outline, "Outline"), (Layer::Doc, "Drills")];
        let mut x = r.x + 16.0;
        for (l, name) in toggles {
            let w = self.ui.text_w(name, 12.0) + 30.0;
            let b = Rect::new(x, r.y, w, 24.0);
            let on = !self.mfg_hidden.contains(&l);
            self.ui.rrect(b, 12.0, if on { alpha(super::pcb::layer_color(l, &t), 0.22) } else { t.panel2 });
            draw_circle(b.x + 12.0, b.y + 12.0, 4.0, if on { super::pcb::layer_color(l, &t) } else { t.text3 });
            self.ui.text(name, b.x + 21.0, b.y + 12.0, 12.0, if on { t.text } else { t.text3 });
            if self.ui.clicked(b) {
                if on {
                    self.mfg_hidden.insert(l);
                } else {
                    self.mfg_hidden.remove(&l);
                }
            }
            x += w + 6.0;
        }
        let area = Rect::new(r.x + 16.0, r.y + 36.0, r.w - 32.0, r.h - 52.0);
        let bb = self.doc.board.outline_box();
        if bb.is_empty() {
            self.ui.text_c("No board outline yet", area.x + area.w / 2.0, area.y + area.h / 2.0, 14.0, t.text2);
            return;
        }
        let b = bb.grow(3.0);
        let zoom = (area.w / b.w()).min(area.h / b.h());
        let doc = self.doc.clone();
        let hidden = self.mfg_hidden.clone();
        self.ui.clip(area);
        self.with_cam(View::Pcb, area, b.center(), zoom, |a| {
            let cu = a.d.cu();
            let mask = Color::from_rgba(doc.board.mask_color[0], doc.board.mask_color[1], doc.board.mask_color[2], 255);
            let board: Vec<Vec2> = doc.board.outline.iter().map(|p| a.w2s(*p)).collect();
            super::pcb::fill_poly_screen(&board, mask);
            if !hidden.contains(&Layer::BotCu) {
                let prims = export::layer_prims(&doc, &a.lib, cu, Layer::BotCu);
                a.draw_prims(&prims, alpha(mix(mask, hex(0x4A90E2), 0.35), 0.6), mask);
            }
            if !hidden.contains(&Layer::TopCu) {
                let prims = export::layer_prims(&doc, &a.lib, cu, Layer::TopCu);
                a.draw_prims(&prims, mix(mask, WHITE, 0.16), mask);
            }
            if !hidden.contains(&Layer::TopMask) {
                let prims = export::layer_prims(&doc, &a.lib, cu, Layer::TopMask);
                a.draw_prims(&prims, hex(0xD8B25A), mask);
            }
            if !hidden.contains(&Layer::TopSilk) {
                let prims = export::layer_prims(&doc, &a.lib, cu, Layer::TopSilk);
                a.draw_prims(&prims, hex(0xF2F2EC), mask);
            }
            if !hidden.contains(&Layer::Doc) {
                for p in cu.pads.iter().filter(|p| p.drill > 0.0) {
                    let q = a.w2s(p.pos);
                    draw_circle(q.x, q.y, p.drill / 2.0 * zoom, hex(0x0A0A0A));
                }
                for v in &doc.board.vias {
                    let q = a.w2s(v.pos);
                    draw_circle(q.x, q.y, v.drill / 2.0 * zoom, hex(0x0A0A0A));
                }
            }
            if !hidden.contains(&Layer::Outline) {
                for i in 0..board.len() {
                    let (p0, p1) = (board[i], board[(i + 1) % board.len()]);
                    draw_line(p0.x, p0.y, p1.x, p1.y, 1.5, hex(0xF2D04B));
                }
            }
        });
        self.ui.unclip();
        self.ui.text(&format!("{:.1} × {:.1} mm · exactly what the Gerber files contain", bb.w(), bb.h()), area.x, area.y + area.h + 8.0, 11.5, t.text3);
    }

    fn mfg_bom(&mut self, r: Rect) {
        let t = self.ui.t;
        let lines = export::bom(&self.doc, &self.lib);
        let cols = [("Designators", 0.24), ("Qty", 0.06), ("Value", 0.12), ("Footprint", 0.14), ("Manufacturer", 0.14), ("MPN", 0.18), ("Unit $", 0.12)];
        let x0 = r.x + 16.0;
        let w = r.w - 32.0;
        let mut y = r.y;
        let mut x = x0;
        self.ui.rect(Rect::new(x0, y, w, 28.0), t.panel2);
        for (c, f) in cols {
            self.ui.text_b(c, x + 8.0, y + 14.0, 12.0, t.text2);
            x += w * f;
        }
        y += 30.0;
        let mut total = 0.0;
        for l in &lines {
            let q = l.designators.len();
            total += l.price * q as f32;
            let vals = [l.designators.join(", "), q.to_string(), l.value.clone(), l.footprint.clone(), l.manufacturer.clone(), if l.mpn.is_empty() { "missing".into() } else { l.mpn.clone() }, format!("{:.2}", l.price)];
            let mut x = x0;
            for (i, (_, f)) in cols.iter().enumerate() {
                let c = if i == 5 && l.mpn.is_empty() { t.warn } else { t.text };
                let mut s = vals[i].clone();
                while self.ui.text_w(&s, 12.0) > w * f - 12.0 && s.len() > 3 {
                    s.pop();
                }
                self.ui.text(&s, x + 8.0, y + 13.0, 12.0, c);
                x += w * f;
            }
            self.ui.hline(x0, x0 + w, y + 26.0, t.line);
            y += 27.0;
        }
        let n: usize = lines.iter().map(|l| l.designators.len()).sum();
        self.ui.text_b(&format!("{} line items · {} parts · ≈ ${:.2} per board (sample catalogue prices)", lines.len(), n, total), x0, y + 16.0, 12.5, t.text);
    }

    fn mfg_pnp(&mut self, r: Rect) {
        let t = self.ui.t;
        let csv = export::pnp_csv(&self.doc, &self.lib);
        let mut y = r.y;
        for (i, line) in csv.lines().enumerate() {
            let cells: Vec<&str> = line.split(',').collect();
            let mut x = r.x + 24.0;
            for c in cells {
                if i == 0 {
                    self.ui.text_b(c, x, y + 12.0, 12.0, t.text2);
                } else {
                    self.ui.text_mono(c, x, y + 12.0, 12.0, t.text);
                }
                x += ((r.w - 48.0) / 7.0).max(90.0);
            }
            y += 24.0;
            if y > r.y + r.h - 20.0 {
                break;
            }
        }
        if csv.lines().count() <= 1 {
            self.ui.text("No surface-mount parts on the board yet. Through-hole parts are hand-soldered and are not in this file.", r.x + 24.0, y + 16.0, 12.5, t.text3);
        }
        let _ = Bx::empty();
    }
}
