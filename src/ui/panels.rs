//! Dockable panels (library, project, layers, inspector, issues) and the
//! context-aware toolbar floating over the canvas.

use super::app::*;
use super::commands;
use super::icons::{self, Icon};
use super::kit::*;
use crate::engine::checks::{Severity, Where};
use crate::engine::geom::*;
use crate::engine::library::{self, footprint_catalog, footprint_for, part_matches};
use crate::engine::model::*;
use crate::engine::netlist::natural_cmp;
use crate::engine::ops;
use macroquad::prelude::*;

enum Ctx {
    Text(String),
    Btn(Icon, &'static str, String),
    Field(&'static str, f32),
    Num(&'static str),
    Layers,
    Sep,
}

impl App {
    /// Draw a preview using a temporary camera mapped into `r`.
    pub fn with_cam<F: FnOnce(&mut App)>(&mut self, view: View, r: Rect, center: Pt, zoom: f32, f: F) {
        let (ov, oc, os, op) = (self.view, self.canvas, self.sch_cam, self.pcb_cam);
        self.view = view;
        self.canvas = r;
        if view == View::Pcb {
            self.pcb_cam = Cam { center, zoom };
        } else {
            self.sch_cam = Cam { center, zoom };
        }
        f(self);
        self.view = ov;
        self.canvas = oc;
        self.sch_cam = os;
        self.pcb_cam = op;
    }

    pub fn draw_context_bar(&mut self) {
        let mut items: Vec<Ctx> = vec![];
        let comps: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
        let pro = self.s.pro;
        if self.view == View::Sch {
            match self.tool {
                Tool::Label => {
                    items.push(Ctx::Text("Net name".into()));
                    items.push(Ctx::Field("ctx.label", 150.0));
                }
                Tool::Text => {
                    items.push(Ctx::Text("Note".into()));
                    items.push(Ctx::Field("ctx.note", 220.0));
                }
                Tool::Wire => {
                    items.push(Ctx::Text(if self.wire_hfirst { "Bend: horizontal first".into() } else { "Bend: vertical first".into() }));
                    items.push(Ctx::Btn(Icon::Swap, "Swap bend direction (Space)", "wire.bend".into()));
                }
                Tool::Place => {
                    let n = self.placing.as_ref().and_then(|p| self.part(p)).map(|p| p.name.clone()).unwrap_or_default();
                    items.push(Ctx::Text(format!("Placing {}", n)));
                    items.push(Ctx::Btn(Icon::Rotate, "Rotate (R)", "cmd:edit.rotate".into()));
                    items.push(Ctx::Btn(Icon::Close, "Cancel (Esc)", "cmd:edit.escape".into()));
                }
                _ => {}
            }
        } else {
            match self.tool {
                Tool::Track => {
                    items.push(Ctx::Layers);
                    items.push(Ctx::Sep);
                    items.push(Ctx::Text("Width".into()));
                    items.push(Ctx::Num("ctx.width"));
                    items.push(Ctx::Btn(Icon::Via, "Add via and switch layer (V)", "route.via".into()));
                }
                Tool::Pour => {
                    items.push(Ctx::Layers);
                    items.push(Ctx::Sep);
                    items.push(Ctx::Text("Net".into()));
                    items.push(Ctx::Field("ctx.pournet", 110.0));
                    items.push(Ctx::Btn(Icon::Pour, "Fill whole board with this net", "cmd:pcb.gnd_pour".into()));
                }
                Tool::Via => items.push(Ctx::Layers),
                Tool::Measure => {
                    if self.measure.is_some() {
                        items.push(Ctx::Btn(Icon::Measure, "Keep as dimension on the documentation layer", "measure.keep".into()));
                    }
                }
                _ => {}
            }
        }
        if self.tool == Tool::Select && !comps.is_empty() {
            items.push(Ctx::Text(if comps.len() == 1 { self.doc.comp(comps[0]).map(|c| c.designator.clone()).unwrap_or_default() } else { format!("{} parts", comps.len()) }));
            items.push(Ctx::Btn(Icon::Rotate, "Rotate 90° (R)", "cmd:edit.rotate".into()));
            if self.view == View::Pcb {
                items.push(Ctx::Btn(Icon::Flip, "Move to the other side of the board (F)", "cmd:edit.mirror".into()));
                items.push(Ctx::Btn(Icon::Lock, "Lock / unlock position", "lock".into()));
                items.push(Ctx::Btn(Icon::Schematic, "Show in schematic (cross-probe)", "probe".into()));
            } else {
                items.push(Ctx::Btn(Icon::Flip, "Mirror (F)", "cmd:edit.mirror".into()));
                items.push(Ctx::Btn(Icon::Board, "Show on board (cross-probe)", "probe".into()));
            }
            if pro && comps.len() > 1 {
                items.push(Ctx::Sep);
                items.push(Ctx::Btn(Icon::AlignLeft, "Align left", "cmd:align.left".into()));
                items.push(Ctx::Btn(Icon::AlignTop, "Align top", "cmd:align.top".into()));
                items.push(Ctx::Btn(Icon::Distribute, "Distribute horizontally", "cmd:align.distx".into()));
            }
            items.push(Ctx::Sep);
            items.push(Ctx::Btn(Icon::Trash, "Delete (Del)", "cmd:edit.delete".into()));
        } else if self.tool == Tool::Select && !self.sel.is_empty() {
            if let Some(n) = self.sel_net() {
                items.push(Ctx::Text(if n.is_empty() { "No net".into() } else { n }));
                items.push(Ctx::Btn(Icon::Highlight, "Highlight this net everywhere (H)", "cmd:pcb.highlight".into()));
            }
            items.push(Ctx::Btn(Icon::Trash, "Delete (Del)", "cmd:edit.delete".into()));
        }
        if self.highlight_net.is_some() && self.tool == Tool::Select && self.sel.is_empty() {
            items.push(Ctx::Text(format!("Highlighting {}", self.highlight_net.clone().unwrap())));
            items.push(Ctx::Btn(Icon::Close, "Clear highlight", "unhl".into()));
        }
        if items.is_empty() {
            self.ctx_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
            return;
        }
        let t = self.ui.t;
        let copper = self.doc.board.copper();
        let width_of = |ui: &Ui, it: &Ctx| -> f32 {
            match it {
                Ctx::Text(s) => ui.text_wb(s, 13.0) + 14.0,
                Ctx::Btn(..) => 32.0,
                Ctx::Field(_, w) => w + 8.0,
                Ctx::Num(_) => 78.0,
                Ctx::Layers => copper.len() as f32 * 44.0 + 4.0,
                Ctx::Sep => 12.0,
            }
        };
        let total: f32 = items.iter().map(|i| width_of(&self.ui, i)).sum::<f32>() + 16.0;
        let r = Rect::new(self.canvas.x + (self.canvas.w - total) / 2.0, self.canvas.y + 10.0, total, 40.0);
        self.ctx_rect = r;
        self.ui.rrect(Rect::new(r.x, r.y + 2.0, r.w, r.h), 9.0, Color::new(0.0, 0.0, 0.0, 0.18));
        self.ui.rrect(r, 9.0, t.panel);
        self.ui.rrect_line(r, 9.0, 1.0, t.line);
        let mut x = r.x + 8.0;
        let cy = r.y + r.h / 2.0;
        let mut action: Option<String> = None;
        for it in &items {
            let w = width_of(&self.ui, it);
            match it {
                Ctx::Text(s) => self.ui.text_b(s, x + 6.0, cy, 13.0, t.text),
                Ctx::Btn(icon, tip, act) => {
                    let key = act.strip_prefix("cmd:").map(|c| commands::pretty(&self.key_for(c))).unwrap_or_default();
                    if self.ui.icon_button(Rect::new(x, cy - 15.0, 30.0, 30.0), *icon, false, tip, "", &key) {
                        action = Some(act.clone());
                    }
                }
                Ctx::Field(id, fw) => {
                    let fr = Rect::new(x + 2.0, cy - 14.0, *fw, 28.0);
                    let mut v = match *id {
                        "ctx.label" => self.label_name.clone(),
                        "ctx.note" => self.note_text.clone(),
                        _ => self.pour_net.clone(),
                    };
                    let (ch, _) = self.ui.field(id, fr, &mut v, "");
                    if ch {
                        match *id {
                            "ctx.label" => self.label_name = v.to_uppercase(),
                            "ctx.note" => self.note_text = v,
                            _ => self.pour_net = v.to_uppercase(),
                        }
                    }
                }
                Ctx::Num(_) => {
                    let fr = Rect::new(x + 2.0, cy - 14.0, 70.0, 28.0);
                    let mut w = self.route.as_ref().map(|r| r.width).unwrap_or(self.doc.rules.track_width);
                    if self.ui.num_field("ctx.width", fr, &mut w, &mut self.numbuf) {
                        let w = w.max(0.05);
                        if let Some(r) = self.route.as_mut() {
                            r.width = w;
                        } else {
                            self.doc.rules.track_width = w;
                            self.touch();
                        }
                    }
                    self.ui.text("mm", fr.x + fr.w - 26.0, cy, 11.0, t.text3);
                }
                Ctx::Layers => {
                    for (i, l) in copper.iter().enumerate() {
                        let b = Rect::new(x + i as f32 * 44.0, cy - 13.0, 40.0, 26.0);
                        let on = self.active_layer == *l;
                        let h = self.ui.hover(b);
                        let c = super::pcb::layer_color(*l, &t);
                        self.ui.rrect(b, 5.0, if on { alpha(c, 0.25) } else if h { t.hover } else { t.panel2 });
                        if on {
                            self.ui.rrect_line(b, 5.0, 1.0, c);
                        }
                        self.ui.text_c(l.short(), b.x + b.w / 2.0, b.y + b.h / 2.0, 11.5, if on { t.text } else { t.text2 });
                        if h {
                            self.ui.tooltip(l.name(), l.name(), l.explain(), &commands::pretty(&self.key_for("pcb.layer")));
                        }
                        if self.ui.clicked(b) {
                            self.active_layer = *l;
                            if let Some(r) = self.route.as_mut() {
                                r.layer = *l;
                            }
                        }
                    }
                }
                Ctx::Sep => self.ui.vline(x + 6.0, cy - 12.0, cy + 12.0, t.line),
            }
            x += w;
        }
        if let Some(a) = action {
            if let Some(c) = a.strip_prefix("cmd:") {
                self.run(c);
            } else {
                match a.as_str() {
                    "wire.bend" => self.wire_hfirst = !self.wire_hfirst,
                    "route.via" => self.route_via(),
                    "probe" => {
                        if let Some(id) = comps.first() {
                            self.cross_probe(*id);
                        }
                    }
                    "lock" => self.edit("Lock / unlock", |a| {
                        for id in &comps {
                            if let Some(pl) = a.doc.comp_mut(*id).and_then(|c| c.pcb.as_mut()) {
                                pl.locked = !pl.locked;
                            }
                        }
                    }),
                    "unhl" => self.highlight_net = None,
                    "measure.keep" => {
                        if let Some((a0, b0)) = self.measure.take() {
                            self.edit("Add dimension", |a| {
                                let id = a.doc.new_id();
                                a.doc.board.dims.push(Dimension { id, a: a0, b: b0 });
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        // Sheet tabs along the bottom of the schematic canvas
        if self.view == View::Sch && self.doc.sheets.len() > 1 {
            let mut x = self.canvas.x + 10.0;
            let y = self.canvas.y + self.canvas.h - 34.0;
            let sheets: Vec<(Id, String, bool)> = self.doc.sheets.iter().map(|s| (s.id, s.name.clone(), s.parent.is_some())).collect();
            for (id, name, child) in sheets {
                let label = if child { format!("› {}", name) } else { name };
                let w = self.ui.text_w(&label, 12.5) + 24.0;
                let b = Rect::new(x, y, w, 26.0);
                let on = id == self.sheet;
                self.ui.rrect(b, 6.0, if on { t.raised } else { alpha(t.panel, 0.9) });
                self.ui.rrect_line(b, 6.0, 1.0, if on { t.accent } else { t.line });
                self.ui.text(&label, b.x + 12.0, b.y + 13.0, 12.5, if on { t.text } else { t.text2 });
                if self.ui.clicked(b) {
                    self.sheet = id;
                    self.sel.clear();
                }
                x += w + 6.0;
            }
        }
    }

    // ------------------------------------------------------------ library

    pub fn panel_library(&mut self, r: Rect) {
        let t = self.ui.t;
        let pad = 12.0;
        let mut y = r.y + 10.0;
        let fr = Rect::new(r.x + pad, y, r.w - 2.0 * pad, 32.0);
        self.ui.anchor("lib.search", fr);
        let mut q = self.lib_q.clone();
        self.ui.field("lib.search", fr, &mut q, "Search parts: 10k 0805, LED, regulator…");
        self.lib_q = q;
        y += 40.0;
        let mut cats = vec!["All".to_string()];
        cats.extend(self.lib.categories());
        if !self.user_parts.is_empty() {
            cats.push("My library".into());
        }
        let mut x = r.x + pad;
        for (i, c) in cats.iter().enumerate() {
            let w = self.ui.text_w(c, 12.0) + 16.0;
            if x + w > r.x + r.w - pad {
                x = r.x + pad;
                y += 26.0;
            }
            let b = Rect::new(x, y, w, 22.0);
            let on = self.lib_cat == i;
            let h = self.ui.hover(b);
            self.ui.rrect(b, 11.0, if on { alpha(t.accent, 0.2) } else if h { t.hover } else { t.panel2 });
            self.ui.text(c, b.x + 8.0, b.y + 11.0, 12.0, if on { t.accent } else { t.text2 });
            if self.ui.clicked(b) {
                self.lib_cat = i;
            }
            x += w + 5.0;
        }
        y += 30.0;
        if let Some(m) = self.ui.segmented(Rect::new(r.x + pad, y, r.w - 2.0 * pad, 26.0), &["Any mount", "Surface", "Through-hole"], self.lib_mount) {
            self.lib_mount = m;
        }
        y += 34.0;
        let cat = cats.get(self.lib_cat).cloned().unwrap_or_else(|| "All".into());
        let mut parts: Vec<PartDef> = self.lib.parts.iter().cloned().chain(self.user_parts.iter().cloned()).collect();
        parts.retain(|p| part_matches(p, &self.lib_q));
        parts.retain(|p| cat == "All" || (cat == "My library" && p.custom) || p.category == cat);
        parts.retain(|p| match self.lib_mount {
            1 => p.mount == Mount::Smd,
            2 => p.mount == Mount::Tht,
            _ => true,
        });
        let preview_h = if self.lib_pick.is_some() { 330.0f32.min(r.h * 0.55) } else { 44.0 };
        let list = Rect::new(r.x, y, r.w, r.y + r.h - y - preview_h);
        self.ui.text(&format!("{} parts", parts.len()), r.x + pad, y - 2.0, 11.0, t.text3);
        let list = Rect::new(list.x, list.y + 8.0, list.w, list.h - 8.0);
        let rh = 46.0;
        let off = self.ui.scroll_area("lib.list", list, parts.len() as f32 * rh);
        self.ui.clip(list);
        let inp = self.ui.inp.clone();
        for (i, p) in parts.iter().enumerate() {
            let rr = Rect::new(r.x + 6.0, list.y + i as f32 * rh - off, r.w - 14.0, rh - 4.0);
            if rr.y + rr.h < list.y || rr.y > list.y + list.h {
                continue;
            }
            let on = self.lib_pick.as_deref() == Some(p.id.as_str());
            let h = self.ui.hover(rr);
            if on {
                self.ui.rrect(rr, 6.0, alpha(t.accent, 0.14));
            } else if h {
                self.ui.rrect(rr, 6.0, t.hover);
            }
            // mini glyph
            let gc = vec2(rr.x + 20.0, rr.y + rr.h / 2.0);
            self.ui.rrect(Rect::new(gc.x - 14.0, gc.y - 14.0, 28.0, 28.0), 6.0, t.panel2);
            icons::draw(if p.power_port { Icon::Ground } else { Icon::Part }, gc, 8.0, t.text3);
            self.ui.text_b(&p.name, rr.x + 42.0, rr.y + 14.0, 13.0, t.text);
            let sub = if p.power_port { "Power symbol · joins net by name".to_string() } else { format!("{} · {} · {}", p.value, p.package, match p.mount { Mount::Smd => "SMD", Mount::Tht => "THT", _ => "—" }) };
            self.ui.text(&sub, rr.x + 42.0, rr.y + 31.0, 11.5, t.text3);
            if p.custom {
                self.ui.badge(rr.x + rr.w - 34.0, rr.y + 14.0, "MY", t.tip);
            }
            if h {
                if inp.pressed[0] {
                    self.lib_pick = Some(p.id.clone());
                    self.ui.drag_id = Some(format!("lib:{}", p.id));
                    if inp.double {
                        self.start_place(&p.id);
                    }
                }
            }
        }
        self.ui.unclip();
        // Drag out of the list onto the canvas
        if let Some(d) = self.ui.drag_id.clone() {
            if let Some(pid) = d.strip_prefix("lib:") {
                if inp.down[0] && !list.contains(inp.mouse) && self.view == View::Sch {
                    self.lib_drag = Some(pid.to_string());
                }
            }
        }
        if !inp.down[0] && !inp.released[0] {
            self.lib_drag = None;
        }
        // Preview
        let pr = Rect::new(r.x, r.y + r.h - preview_h, r.w, preview_h);
        self.ui.hline(pr.x, pr.x + pr.w, pr.y, t.line);
        if let Some(pid) = self.lib_pick.clone() {
            if let Some(p) = self.part(&pid).cloned() {
                self.part_preview(&p, Rect::new(pr.x + pad, pr.y + 8.0, pr.w - 2.0 * pad, pr.h - 52.0));
                let by = pr.y + pr.h - 40.0;
                if self.ui.button("lib.place", Rect::new(pr.x + pad, by, (pr.w - 2.0 * pad) * 0.5 - 4.0, 30.0), "Place in schematic", true) {
                    self.start_place(&pid);
                }
                self.ui.anchor("lib.place", Rect::new(pr.x + pad, by, (pr.w - 2.0 * pad) * 0.5 - 4.0, 30.0));
                if self.ui.button("lib.new", Rect::new(pr.x + pr.w * 0.5 + 2.0, by, (pr.w - 2.0 * pad) * 0.5 - 4.0, 30.0), "New custom part…", false) {
                    self.run("part.create");
                }
            }
        } else if self.ui.button("lib.new2", Rect::new(pr.x + pad, pr.y + 7.0, pr.w - 2.0 * pad, 30.0), "Create a custom part…", false) {
            self.run("part.create");
        }
    }

    pub fn part_preview(&mut self, p: &PartDef, r: Rect) {
        let t = self.ui.t;
        let half = (r.w - 8.0) / 2.0;
        let sym_r = Rect::new(r.x, r.y, half, 110.0);
        let fp_r = Rect::new(r.x + half + 8.0, r.y, half, 110.0);
        for (rr, label) in [(sym_r, "Symbol"), (fp_r, "Footprint")] {
            self.ui.rrect(rr, 6.0, t.canvas);
            self.ui.rrect_line(rr, 6.0, 1.0, t.line);
            self.ui.text(label, rr.x + 6.0, rr.y + 10.0, 10.5, t.text3);
        }
        let ghost = Component { id: 0, part: p.id.clone(), designator: format!("{}?", p.prefix), value: p.value.clone(), sheet: 0, pos: pt(0.0, 0.0), rot: 0, mirror: false, pcb: None, fields: Default::default(), footprint: String::new(), unit: 0, unit_of: None, ref_at: None, val_at: None, hide_texts: 0, text_size: 0.0 };
        let bb = super::sch::sym_bbox(&ghost, p).grow(14.0);
        let zoom = ((sym_r.w - 10.0) / bb.w()).min((sym_r.h - 16.0) / bb.h()).min(2.0);
        let pc = p.clone();
        self.ui.clip(sym_r);
        self.with_cam(View::Sch, Rect::new(sym_r.x, sym_r.y + 6.0, sym_r.w, sym_r.h - 6.0), bb.center(), zoom, |a| a.draw_symbol(&ghost, &pc, 1.0, None));
        self.ui.unclip();
        if let Some(fp) = &p.footprint {
            let mut b = Bx::empty();
            b.add_pt(-fp.court);
            b.add_pt(fp.court);
            let b = b.grow(0.8);
            let zoom = ((fp_r.w - 10.0) / b.w()).min((fp_r.h - 16.0) / b.h());
            let fpc = fp.clone();
            self.ui.clip(fp_r);
            self.with_cam(View::Pcb, Rect::new(fp_r.x, fp_r.y + 6.0, fp_r.w, fp_r.h - 6.0), pt(0.0, 0.0), zoom, |a| {
                for pd in &fpc.pads {
                    a.draw_pad_s(pd.pos, pd.size, pd.shape, 0.0, if pd.drill > 0.0 { hex(0xC8A24A) } else { hex(0xE8734A) });
                    if pd.drill > 0.0 {
                        let q = a.w2s(pd.pos);
                        draw_circle(q.x, q.y, pd.drill / 2.0 * zoom, a.ui.t.canvas);
                    }
                }
                for (s0, s1) in &fpc.silk {
                    let (q0, q1) = (a.w2s(*s0), a.w2s(*s1));
                    draw_line(q0.x, q0.y, q1.x, q1.y, 1.0, a.ui.t.text2);
                }
            });
            self.ui.unclip();
            self.ui.text_r(&fp.name, fp_r.x + fp_r.w - 6.0, fp_r.y + fp_r.h - 9.0, 10.5, t.text3);
        } else {
            self.ui.text_c("No footprint", fp_r.x + fp_r.w / 2.0, fp_r.y + fp_r.h / 2.0, 12.0, t.text3);
        }
        // Metadata
        let mut y = r.y + 122.0;
        self.ui.text_b(&p.name, r.x, y, 14.0, t.text);
        y += 18.0;
        y += self.ui.para(&p.description, r.x, y, r.w, 12.0, t.text2) + 4.0;
        let mut rows: Vec<(String, String)> = vec![];
        if !p.mpn.is_empty() {
            rows.push(("Manufacturer".into(), format!("{} · {}", p.manufacturer, p.mpn)));
        }
        if !p.supplier.is_empty() {
            rows.push(("Supplier".into(), format!("{} {} · {} in stock · ${:.2}", p.supplier, p.supplier_pn, p.stock, p.price)));
        }
        if p.model.is_some() {
            let m = p.model.as_ref().unwrap();
            rows.push(("3D body".into(), format!("{:.1} × {:.1} × {:.1} mm", m.size[0], m.size[1], m.size[2])));
        }
        for (k, v) in &p.specs {
            rows.push((k.clone(), v.clone()));
        }
        if !p.datasheet.is_empty() {
            rows.push(("Datasheet".into(), p.datasheet.clone()));
        }
        for (k, v) in rows {
            if y > r.y + r.h - 8.0 {
                break;
            }
            self.ui.text(&k, r.x, y + 8.0, 11.5, t.text3);
            self.ui.text(&v, r.x + 92.0, y + 8.0, 11.5, t.text);
            y += 17.0;
        }
    }

    // ------------------------------------------------------------ project

    pub fn panel_project(&mut self, r: Rect) {
        let t = self.ui.t;
        let pad = 12.0;
        let content_h = 900.0 + self.d.net.nets.len() as f32 * 24.0 + self.doc.versions.len() as f32 * 30.0;
        let off = self.ui.scroll_area("proj", r, content_h);
        let mut y = r.y + 12.0 - off;
        let w = r.w - 2.0 * pad;
        let x = r.x + pad;
        self.ui.section(x, y + 4.0, w, "Project");
        y += 16.0;
        let mut name = self.doc.name.clone();
        let (ch, _) = self.ui.field("proj.name", Rect::new(x, y, w, 30.0), &mut name, "Project name");
        if ch {
            self.doc.name = name;
            self.touch();
        }
        y += 38.0;
        let path = self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "Not saved yet".into());
        self.ui.text(&path, x, y + 6.0, 11.0, t.text3);
        y += 22.0;
        // Search
        self.ui.section(x, y + 4.0, w, "Find in project");
        y += 16.0;
        let mut q = self.project_q.clone();
        self.ui.field("proj.search", Rect::new(x, y, w, 30.0), &mut q, "Part, value or net…");
        self.project_q = q;
        y += 38.0;
        if !self.project_q.trim().is_empty() {
            let ql = self.project_q.to_lowercase();
            let mut comps: Vec<(Id, String)> = self.doc.components.iter().filter(|c| !c.designator.starts_with('#')).filter(|c| c.designator.to_lowercase().contains(&ql) || c.value.to_lowercase().contains(&ql) || self.part(&c.part).map(|p| p.name.to_lowercase().contains(&ql)).unwrap_or(false)).map(|c| (c.id, format!("{}  {}", c.designator, c.value))).collect();
            comps.sort_by(|a, b| natural_cmp(&a.1, &b.1));
            let nets: Vec<String> = self.d.net.nets.iter().filter(|n| n.name.to_lowercase().contains(&ql)).map(|n| n.name.clone()).collect();
            for (id, label) in comps.iter().take(20) {
                let rr = Rect::new(x - 4.0, y, w + 8.0, 24.0);
                if self.ui.hover(rr) {
                    self.ui.rrect(rr, 4.0, t.hover);
                }
                icons::draw(Icon::Part, vec2(x + 6.0, y + 12.0), 5.0, t.text3);
                self.ui.text(label, x + 18.0, y + 12.0, 12.5, t.text);
                if self.ui.clicked(rr) {
                    let (s, p) = self.doc.comp(*id).map(|c| (c.sheet, c.pos)).unwrap();
                    self.sel = vec![Sel::Comp(*id)];
                    if self.view == View::Pcb {
                        self.cross_probe(*id);
                        self.view = View::Pcb;
                        if let Some(pl) = self.doc.comp(*id).and_then(|c| c.pcb.as_ref()) {
                            let pp = pl.pos;
                            self.goto(Where::Board, pp);
                        }
                    } else {
                        self.goto(Where::Sheet(s), p);
                    }
                }
                y += 24.0;
            }
            for n in nets.iter().take(20) {
                let rr = Rect::new(x - 4.0, y, w + 8.0, 24.0);
                if self.ui.hover(rr) {
                    self.ui.rrect(rr, 4.0, t.hover);
                }
                icons::draw(Icon::Highlight, vec2(x + 6.0, y + 12.0), 5.0, t.text3);
                self.ui.text(n, x + 18.0, y + 12.0, 12.5, t.text);
                if self.ui.clicked(rr) {
                    self.highlight_net = Some(n.clone());
                }
                y += 24.0;
            }
            if comps.is_empty() && nets.is_empty() {
                self.ui.text("Nothing found", x, y + 8.0, 12.0, t.text3);
                y += 20.0;
            }
            y += 10.0;
        }
        // Sheets
        self.ui.section(x, y + 4.0, w, "Schematic sheets");
        let addb = Rect::new(x + w - 24.0, y - 4.0, 22.0, 22.0);
        if self.ui.icon_button(addb, Icon::Plus, false, "Add sheet", "Add another schematic page.", "") {
            self.run("sch.add_sheet");
        }
        if self.s.pro {
            let addc = Rect::new(x + w - 50.0, y - 4.0, 22.0, 22.0);
            if self.ui.icon_button(addc, Icon::Sheet, false, "Add child sheet", "Create a sub-sheet under the current sheet (hierarchical design).", "") {
                self.run("sch.add_child");
            }
        }
        y += 20.0;
        let sheets: Vec<(Id, String, usize)> = {
            let mut out = vec![];
            fn walk(doc: &Document, parent: Option<Id>, depth: usize, out: &mut Vec<(Id, String, usize)>) {
                for s in doc.sheets.iter().filter(|s| s.parent == parent) {
                    out.push((s.id, s.name.clone(), depth));
                    walk(doc, Some(s.id), depth + 1, out);
                }
            }
            walk(&self.doc, None, 0, &mut out);
            out
        };
        for (id, name, depth) in sheets {
            let rr = Rect::new(x - 4.0, y, w + 8.0, 26.0);
            let on = id == self.sheet && self.view == View::Sch;
            if on {
                self.ui.rrect(rr, 4.0, alpha(t.accent, 0.14));
            } else if self.ui.hover(rr) {
                self.ui.rrect(rr, 4.0, t.hover);
            }
            let ix = x + 6.0 + depth as f32 * 16.0;
            icons::draw(Icon::Sheet, vec2(ix, y + 13.0), 6.0, if on { t.accent } else { t.text3 });
            let n = self.doc.components.iter().filter(|c| c.sheet == id && !c.designator.starts_with('#')).count();
            self.ui.text(&name, ix + 12.0, y + 13.0, 12.5, t.text);
            self.ui.text_r(&format!("{} parts", n), x + w, y + 13.0, 11.0, t.text3);
            if self.ui.clicked(rr) {
                self.sheet = id;
                self.view = View::Sch;
                self.sel.clear();
            }
            y += 27.0;
        }
        if let Some(cur) = self.doc.sheet(self.sheet).map(|s| s.name.clone()) {
            let mut nm = cur.clone();
            let (ch, _) = self.ui.field("proj.sheetname", Rect::new(x, y + 4.0, w - 36.0, 28.0), &mut nm, "Sheet name");
            if ch {
                let sid = self.sheet;
                if let Some(s) = self.doc.sheet_mut(sid) {
                    s.name = nm;
                }
                self.touch();
            }
            if self.doc.sheets.len() > 1 {
                if self.ui.icon_button(Rect::new(x + w - 30.0, y + 4.0, 28.0, 28.0), Icon::Trash, false, "Delete this sheet", "Removes the sheet and its parts. You can undo this.", "") {
                    let sid = self.sheet;
                    self.edit("Delete sheet", |a| {
                        a.doc.sheets.retain(|s| s.id != sid);
                        a.doc.components.retain(|c| c.sheet != sid);
                        for s in a.doc.sheets.iter_mut() {
                            if s.parent == Some(sid) {
                                s.parent = None;
                            }
                        }
                    });
                    self.sheet = self.doc.sheets[0].id;
                }
            }
            y += 40.0;
        }
        // Board summary
        self.ui.section(x, y + 6.0, w, "Board");
        y += 20.0;
        let bb = self.doc.board.outline_box();
        let cu = self.d.cu();
        let info = format!("{:.1} × {:.1} mm · {} layers · {}/{} nets routed", bb.w(), bb.h(), self.doc.board.copper().len(), cu.routed_nets, cu.total_nets);
        self.ui.text(&info, x, y + 8.0, 12.0, t.text2);
        y += 26.0;
        // Nets
        self.ui.section(x, y + 6.0, w, &format!("Nets ({})", self.d.net.nets.len()));
        y += 22.0;
        let nets: Vec<(String, usize)> = self.d.net.nets.iter().map(|n| (n.name.clone(), n.pins.len())).collect();
        for (n, pins) in nets {
            let rr = Rect::new(x - 4.0, y, w + 8.0, 22.0);
            let on = self.highlight_net.as_deref() == Some(n.as_str());
            if on {
                self.ui.rrect(rr, 4.0, alpha(t.warn, 0.15));
            } else if self.ui.hover(rr) {
                self.ui.rrect(rr, 4.0, t.hover);
            }
            self.ui.text(&n, x + 4.0, y + 11.0, 12.0, t.text);
            let len = self.d.cu().net_lengths.get(&n).copied().unwrap_or(0.0);
            let right = if self.s.pro && len > 0.0 { format!("{} pins · {:.1} mm", pins, len) } else { format!("{} pins", pins) };
            self.ui.text_r(&right, x + w, y + 11.0, 11.0, t.text3);
            if self.ui.clicked(rr) {
                self.highlight_net = if on { None } else { Some(n.clone()) };
            }
            if self.ui.hover(rr) {
                self.ui.tooltip(&format!("net{}", n), &n, "Click to highlight this net in both editors.", "");
            }
            y += 22.0;
        }
        y += 12.0;
        // Versions
        self.ui.section(x, y + 6.0, w, "Version history");
        y += 20.0;
        let mut vl = self.version_label.clone();
        self.ui.field("proj.vlabel", Rect::new(x, y, w - 86.0, 28.0), &mut vl, "Label, e.g. 'Sent to factory'");
        self.version_label = vl;
        if self.ui.button("proj.vsave", Rect::new(x + w - 80.0, y, 80.0, 28.0), "Save", false) {
            self.save_version();
        }
        y += 36.0;
        if self.doc.versions.is_empty() {
            y += self.ui.para("Snapshots let you compare what changed and go back safely.", x, y, w, 12.0, t.text3);
        }
        let versions: Vec<(usize, String, u64)> = self.doc.versions.iter().enumerate().rev().map(|(i, v)| (i, v.label.clone(), v.time)).collect();
        for (i, label, time) in versions {
            self.ui.text(&label, x, y + 10.0, 12.5, t.text);
            let age = now_secs().saturating_sub(time);
            let when = if age < 60 { "just now".into() } else if age < 3600 { format!("{} min ago", age / 60) } else if age < 86400 { format!("{} h ago", age / 3600) } else { format!("{} days ago", age / 86400) };
            self.ui.text(&when, x, y + 25.0, 11.0, t.text3);
            if self.ui.ghost_button(Rect::new(x + w - 132.0, y + 4.0, 64.0, 24.0), "Compare", t.accent) {
                if let Ok(old) = serde_json::from_str::<Document>(&self.doc.versions[i].doc) {
                    let lines = ops::diff(&old, &self.doc);
                    self.modal = Some(Modal::Diff { title: format!("Changes since '{}'", label), lines });
                }
            }
            if self.ui.ghost_button(Rect::new(x + w - 64.0, y + 4.0, 64.0, 24.0), "Restore", t.text2) {
                let s = self.doc.versions[i].doc.clone();
                let before = self.snapshot();
                if let Ok(mut d) = serde_json::from_str::<Document>(&s) {
                    d.versions = std::mem::take(&mut self.doc.versions);
                    self.doc = d;
                    self.commit(&format!("Restore '{}'", label), before);
                    self.toast(&format!("Restored '{}' (undo is available)", label), t.ok);
                }
            }
            y += 36.0;
        }
        let _ = y;
    }

    // ------------------------------------------------------------ layers

    pub fn panel_layers(&mut self, r: Rect) {
        let t = self.ui.t;
        let pad = 12.0;
        let x = r.x + pad;
        let w = r.w - 2.0 * pad;
        let mut y = r.y + 12.0;
        self.ui.section(x, y + 4.0, w, "Copper");
        y += 18.0;
        let copper = self.doc.board.copper();
        let others = [Layer::TopSilk, Layer::BotSilk, Layer::Outline, Layer::Doc];
        for (i, l) in copper.iter().chain(others.iter()).enumerate() {
            if i == copper.len() {
                y += 8.0;
                self.ui.section(x, y + 4.0, w, "Other layers");
                y += 18.0;
            }
            let rr = Rect::new(x - 4.0, y, w + 8.0, 28.0);
            let on = self.active_layer == *l;
            if on {
                self.ui.rrect(rr, 5.0, alpha(t.accent, 0.12));
            } else if self.ui.hover(rr) {
                self.ui.rrect(rr, 5.0, t.hover);
            }
            let c = super::pcb::layer_color(*l, &t);
            self.ui.rrect(Rect::new(x + 2.0, y + 8.0, 12.0, 12.0), 3.0, c);
            self.ui.text(l.name(), x + 24.0, y + 14.0, 12.5, t.text);
            let hidden = self.hidden.contains(l);
            let eye = Rect::new(x + w - 26.0, y + 2.0, 24.0, 24.0);
            if self.ui.icon_button(eye, if hidden { Icon::EyeOff } else { Icon::Eye }, false, if hidden { "Show layer" } else { "Hide layer" }, "", "") {
                if hidden {
                    self.hidden.remove(l);
                } else {
                    self.hidden.insert(*l);
                }
            } else if self.ui.clicked(rr) && l.is_copper() {
                self.active_layer = *l;
            }
            if self.ui.hover(rr) && !self.ui.hover(eye) {
                self.ui.tooltip(l.name(), l.name(), l.explain(), "");
            }
            y += 30.0;
        }
        y += 10.0;
        let mut rn = self.show_ratsnest;
        if self.ui.checkbox(Rect::new(x, y, w, 24.0), "Show ratsnest (unrouted connections)", &mut rn) {
            self.show_ratsnest = rn;
        }
        y += 30.0;
        let mut lc = self.s.live_checks;
        if self.ui.checkbox(Rect::new(x, y, w, 24.0), "Live design checks", &mut lc) {
            self.s.live_checks = lc;
            self.s.save();
            self.touch();
        }
        y += 40.0;
        self.ui.section(x, y, w, "Board");
        y += 14.0;
        let cur = match self.doc.board.copper_layers {
            0..=2 => 0,
            3..=4 => 1,
            _ => 2,
        };
        if self.s.pro {
            if let Some(i) = self.ui.segmented(Rect::new(x, y, w, 28.0), &["2 layers", "4 layers", "6 layers"], cur) {
                let n = [2u8, 4, 6][i];
                self.edit("Change layer count", |a| {
                    a.doc.board.copper_layers = n;
                    a.doc.board.stack = Board::default_stack(n);
                    let cl = a.doc.board.copper();
                    for tr in a.doc.board.tracks.iter_mut() {
                        if !cl.contains(&tr.layer) {
                            tr.layer = Layer::BotCu;
                        }
                    }
                });
            }
            y += 36.0;
            if self.ui.button("stack", Rect::new(x, y, w, 30.0), "Layer stackup & impedance…", false) {
                self.run("pcb.stackup");
            }
            y += 38.0;
            if self.ui.button("rules", Rect::new(x, y, w, 30.0), "Design rules & net classes…", false) {
                self.run("pcb.rules");
            }
        } else {
            self.ui.para(&format!("{} copper layers. Switch to Pro mode to change the stackup and rules.", self.doc.board.copper().len()), x, y, w, 12.0, t.text3);
        }
    }

    // ------------------------------------------------------------ inspector

    fn row_label(&self, x: f32, y: f32, s: &str) {
        self.ui.text(s, x, y + 14.0, 12.0, self.ui.t.text2);
    }

    fn help_dot(&mut self, x: f32, y: f32, term: &str) {
        let r = Rect::new(x, y + 6.0, 16.0, 16.0);
        let h = self.ui.hover(r);
        draw_circle_lines(r.x + 8.0, r.y + 8.0, 6.5, 1.0, if h { self.ui.t.accent } else { self.ui.t.text3 });
        self.ui.text_c("?", r.x + 8.0, r.y + 8.0, 10.0, if h { self.ui.t.accent } else { self.ui.t.text3 });
        if h {
            if let Some((_, d)) = commands::GLOSSARY.iter().find(|(k, _)| *k == term) {
                self.ui.tooltip(term, term, d, "");
            }
        }
    }

    pub fn panel_inspector(&mut self, r: Rect) {
        let t = self.ui.t;
        let pad = 14.0;
        let x = r.x + pad;
        let w = r.w - 2.0 * pad;
        let off = self.ui.scroll_area("insp", r, 1000.0);
        let mut y = r.y + 12.0 - off;
        self.ui.drawn.insert("inspector", true);
        let comps: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
        let lx = x + 96.0;
        let fw = w - 96.0;
        if comps.len() == 1 {
            let id = comps[0];
            let Some(c) = self.doc.comp(id).cloned() else { return };
            let Some(part) = self.part(&c.part).cloned() else { return };
            self.ui.text_b(&c.designator, x, y + 10.0, 18.0, t.text);
            self.ui.text(&part.name, x + self.ui.text_wb(&c.designator, 18.0) + 10.0, y + 11.0, 12.5, t.text2);
            y += 28.0;
            y += self.ui.para(&part.description, x, y, w, 12.0, t.text3) + 8.0;
            if part.power_port {
                self.row_label(x, y, "Net name");
                let mut v = c.value.clone();
                let (_, sub) = self.ui.field("insp.val", Rect::new(lx, y, fw, 28.0), &mut v, "");
                if sub && v != c.value {
                    self.edit("Rename power net", |a| a.doc.comp_mut(id).unwrap().value = v.to_uppercase());
                }
                return;
            }
            self.row_label(x, y, "Designator");
            self.help_dot(x + 70.0, y, "Designator");
            let mut v = c.designator.clone();
            let (_, sub) = self.ui.field("insp.des", Rect::new(lx, y, fw, 28.0), &mut v, "");
            if sub && v != c.designator && !v.trim().is_empty() {
                self.edit("Rename part", |a| a.doc.comp_mut(id).unwrap().designator = v.trim().to_string());
            }
            y += 34.0;
            self.row_label(x, y, "Value");
            let mut v = c.value.clone();
            let (_, sub) = self.ui.field("insp.val", Rect::new(lx, y, fw, 28.0), &mut v, "");
            if sub && v != c.value {
                self.edit("Change value", |a| a.doc.comp_mut(id).unwrap().value = v.clone());
            }
            y += 34.0;
            self.row_label(x, y, "Footprint");
            self.help_dot(x + 62.0, y, "Footprint");
            let fpn = footprint_for(&part, &c.footprint).map(|f| f.name).unwrap_or_else(|| "None — choose one".into());
            let fr = Rect::new(lx, y, fw, 28.0);
            if self.ui.button("insp.fp", fr, &fpn, false) {
                self.modal = Some(Modal::Footprint { comp: id, q: String::new() });
            }
            y += 34.0;
            self.row_label(x, y, "Part number");
            let mut v = c.fields.get("MPN").cloned().unwrap_or_else(|| part.mpn.clone());
            let (_, sub) = self.ui.field("insp.mpn", Rect::new(lx, y, fw, 28.0), &mut v, "Manufacturer part no.");
            if sub && Some(&v) != c.fields.get("MPN") && v != part.mpn {
                self.edit("Set part number", |a| {
                    a.doc.comp_mut(id).unwrap().fields.insert("MPN".into(), v.clone());
                });
            }
            y += 34.0;
            let mut dnp = c.fields.get("DNP").map(|v| v == "yes").unwrap_or(false);
            if self.ui.checkbox(Rect::new(x, y, w, 24.0), "Do not populate (leave off the BOM)", &mut dnp) {
                self.edit("Toggle do-not-populate", |a| {
                    a.doc.comp_mut(id).unwrap().fields.insert("DNP".into(), if dnp { "yes".into() } else { "no".into() });
                });
            }
            y += 32.0;
            if let Some(pl) = c.pcb.clone() {
                self.ui.section(x, y + 6.0, w, "On the board");
                y += 20.0;
                self.row_label(x, y, "Position");
                let mut px = pl.pos.x;
                let mut py = pl.pos.y;
                let hw = (fw - 6.0) / 2.0;
                let ch1 = self.ui.num_field("insp.px", Rect::new(lx, y, hw, 28.0), &mut px, &mut self.numbuf);
                let ch2 = self.ui.num_field("insp.py", Rect::new(lx + hw + 6.0, y, hw, 28.0), &mut py, &mut self.numbuf);
                if ch1 || ch2 {
                    self.edit("Move part", |a| a.doc.comp_mut(id).unwrap().pcb.as_mut().unwrap().pos = pt(px, py));
                }
                y += 34.0;
                self.row_label(x, y, "Side");
                if let Some(i) = self.ui.segmented(Rect::new(lx, y, fw, 28.0), &["Top", "Bottom"], pl.bottom as usize) {
                    self.edit("Flip part", |a| a.doc.comp_mut(id).unwrap().pcb.as_mut().unwrap().bottom = i == 1);
                }
                y += 34.0;
                self.row_label(x, y, "Rotation");
                if let Some(i) = self.ui.segmented(Rect::new(lx, y, fw, 28.0), &["0°", "90°", "180°", "270°"], pl.rot as usize % 4) {
                    self.edit("Rotate part", |a| a.doc.comp_mut(id).unwrap().pcb.as_mut().unwrap().rot = i as u8);
                }
                y += 36.0;
            }
            let label = if self.view == View::Pcb { "Show in schematic" } else { "Show on board" };
            if self.ui.button("insp.probe", Rect::new(x, y, w, 30.0), label, false) {
                self.cross_probe(id);
            }
            y += 42.0;
            self.ui.section(x, y + 6.0, w, "Part details");
            y += 20.0;
            let mut rows = vec![("Manufacturer".to_string(), part.manufacturer.clone()), ("Supplier".to_string(), format!("{} {}", part.supplier, part.supplier_pn)), ("Price".to_string(), format!("${:.2} · {} in stock", part.price, part.stock))];
            for (k, v) in &part.specs {
                rows.push((k.clone(), v.clone()));
            }
            for (k, v) in rows {
                self.ui.text(&k, x, y + 8.0, 11.5, t.text3);
                self.ui.text(&v, lx, y + 8.0, 11.5, t.text);
                y += 18.0;
            }
            y += 8.0;
            // Pin list with their nets
            self.ui.section(x, y + 6.0, w, "Pins");
            y += 20.0;
            for p in &part.symbol.pins {
                let net = self.d.net.pin_net.get(&(c.id, p.num.clone())).cloned().unwrap_or_else(|| "not connected".into());
                self.ui.text(&format!("{}  {}", p.num, p.name), x, y + 8.0, 11.5, t.text2);
                self.ui.text(&net, lx, y + 8.0, 11.5, if net == "not connected" { t.warn } else { t.text });
                y += 18.0;
            }
            return;
        }
        if comps.len() > 1 {
            self.ui.text_b(&format!("{} parts selected", comps.len()), x, y + 10.0, 16.0, t.text);
            y += 30.0;
            y += self.ui.para("Changes here apply to every selected part (batch edit).", x, y, w, 12.0, t.text3) + 8.0;
            self.row_label(x, y, "Set value");
            let mut v = self.numbuf.get("batch.value").cloned().unwrap_or_default();
            let (_, sub) = self.ui.field("insp.bval", Rect::new(lx, y, fw, 28.0), &mut v, "e.g. 4.7k");
            self.numbuf.insert("batch.value".into(), v.clone());
            if sub && !v.trim().is_empty() {
                self.edit("Batch set value", |a| {
                    for id in &comps {
                        a.doc.comp_mut(*id).unwrap().value = v.trim().to_string();
                    }
                });
                self.numbuf.remove("batch.value");
            }
            y += 36.0;
            if self.view == View::Pcb {
                self.row_label(x, y, "Side");
                if let Some(i) = self.ui.segmented(Rect::new(lx, y, fw, 28.0), &["All top", "All bottom"], 2) {
                    self.edit("Batch flip", |a| {
                        for id in &comps {
                            if let Some(pl) = a.doc.comp_mut(*id).and_then(|c| c.pcb.as_mut()) {
                                pl.bottom = i == 1;
                            }
                        }
                    });
                }
                y += 36.0;
            }
            if self.s.pro {
                self.ui.section(x, y + 6.0, w, "Arrange");
                y += 20.0;
                let bw = (w - 16.0) / 5.0;
                for (i, (icon, cmd, tip)) in [(Icon::AlignLeft, "align.left", "Align left"), (Icon::AlignTop, "align.top", "Align top"), (Icon::Panel, "align.hcenter", "Align centres"), (Icon::Distribute, "align.distx", "Distribute horizontally"), (Icon::Distribute, "align.disty", "Distribute vertically")].iter().enumerate() {
                    if self.ui.icon_button(Rect::new(x + i as f32 * (bw + 4.0), y, bw, 30.0), *icon, false, tip, "", "") {
                        self.run(cmd);
                    }
                }
            }
            return;
        }
        // Copper items
        let tracks: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Track(i) = s { Some(*i) } else { None }).collect();
        if !tracks.is_empty() {
            let first = self.doc.board.tracks.iter().find(|t| t.id == tracks[0]).cloned();
            if let Some(tr) = first {
                self.ui.text_b(if tracks.len() == 1 { "Track" } else { "Tracks" }, x, y + 10.0, 16.0, t.text);
                self.help_dot(x + 60.0, y - 4.0, "Track");
                y += 30.0;
                self.row_label(x, y, "Net");
                self.ui.text(if tr.net.is_empty() { "no net" } else { &tr.net }, lx, y + 14.0, 12.5, t.text);
                y += 30.0;
                self.row_label(x, y, "Width (mm)");
                let mut wv = tr.width;
                if self.ui.num_field("insp.tw", Rect::new(lx, y, fw, 28.0), &mut wv, &mut self.numbuf) {
                    let wv = wv.max(0.05);
                    self.edit("Change track width", |a| {
                        for t in a.doc.board.tracks.iter_mut() {
                            if tracks.contains(&t.id) {
                                t.width = wv;
                            }
                        }
                    });
                }
                y += 34.0;
                let cl = self.doc.board.copper();
                let names: Vec<&str> = cl.iter().map(|l| l.short()).collect();
                let cur = cl.iter().position(|l| *l == tr.layer).unwrap_or(0);
                self.row_label(x, y, "Layer");
                if let Some(i) = self.ui.segmented(Rect::new(lx, y, fw, 28.0), &names, cur) {
                    let l = cl[i];
                    self.edit("Change track layer", |a| {
                        for t in a.doc.board.tracks.iter_mut() {
                            if tracks.contains(&t.id) {
                                t.layer = l;
                            }
                        }
                    });
                }
                y += 34.0;
                let len: f32 = self.doc.board.tracks.iter().filter(|t| tracks.contains(&t.id)).map(|t| t.a.dist(t.b)).sum();
                let total = self.d.cu().net_lengths.get(&tr.net).copied().unwrap_or(0.0);
                self.row_label(x, y, "Length");
                self.ui.text(&format!("{:.2} mm selected · {:.2} mm whole net", len, total), lx, y + 14.0, 12.0, t.text);
                y += 30.0;
                let amps = trace_current(tr.width, 1.0);
                self.row_label(x, y, "Current");
                self.ui.text(&format!("≈ {:.1} A (1 oz, 10 °C rise, outer layer)", amps), lx, y + 14.0, 12.0, t.text2);
            }
            return;
        }
        if let Some(Sel::Via(id)) = self.sel.first().cloned() {
            if let Some(v) = self.doc.board.vias.iter().find(|v| v.id == id).cloned() {
                self.ui.text_b("Via", x, y + 10.0, 16.0, t.text);
                self.help_dot(x + 34.0, y - 4.0, "Via");
                y += 30.0;
                self.row_label(x, y, "Net");
                self.ui.text(if v.net.is_empty() { "no net" } else { &v.net }, lx, y + 14.0, 12.5, t.text);
                y += 30.0;
                let mut dia = v.dia;
                let mut drill = v.drill;
                self.row_label(x, y, "Diameter");
                let c1 = self.ui.num_field("insp.vd", Rect::new(lx, y, fw, 28.0), &mut dia, &mut self.numbuf);
                y += 34.0;
                self.row_label(x, y, "Hole");
                let c2 = self.ui.num_field("insp.vh", Rect::new(lx, y, fw, 28.0), &mut drill, &mut self.numbuf);
                if c1 || c2 {
                    self.edit("Change via", |a| {
                        if let Some(v) = a.doc.board.vias.iter_mut().find(|v| v.id == id) {
                            v.dia = dia;
                            v.drill = drill;
                        }
                    });
                }
                y += 34.0;
                self.help_dot(x, y, "Annular ring");
                self.ui.text(&format!("Annular ring {:.2} mm", (v.dia - v.drill) / 2.0), x + 22.0, y + 14.0, 12.0, t.text2);
            }
            return;
        }
        if let Some(Sel::Pour(id)) = self.sel.first().cloned() {
            if let Some(po) = self.doc.board.pours.iter().find(|v| v.id == id).cloned() {
                self.ui.text_b("Copper pour", x, y + 10.0, 16.0, t.text);
                self.help_dot(x + 100.0, y - 4.0, "Copper pour");
                y += 30.0;
                self.row_label(x, y, "Net");
                let mut n = po.net.clone();
                let (_, sub) = self.ui.field("insp.pn", Rect::new(lx, y, fw, 28.0), &mut n, "GND");
                if sub && n != po.net {
                    self.edit("Change pour net", |a| a.doc.board.pours.iter_mut().find(|p| p.id == id).unwrap().net = n.to_uppercase());
                }
                y += 34.0;
                self.row_label(x, y, "Layer");
                self.ui.text(po.layer.name(), lx, y + 14.0, 12.5, t.text);
            }
            return;
        }
        if let Some(Sel::Label(id)) = self.sel.first().cloned() {
            let sid = self.sheet;
            if let Some(l) = self.doc.sheet(sid).and_then(|s| s.labels.iter().find(|l| l.id == id)).cloned() {
                self.ui.text_b("Net label", x, y + 10.0, 16.0, t.text);
                self.help_dot(x + 78.0, y - 4.0, "Net label");
                y += 30.0;
                self.row_label(x, y, "Name");
                let mut n = l.name.clone();
                let (_, sub) = self.ui.field("insp.ln", Rect::new(lx, y, fw, 28.0), &mut n, "");
                if sub && n != l.name && !n.trim().is_empty() {
                    self.edit("Rename net label", |a| {
                        if let Some(l) = a.doc.sheet_mut(sid).and_then(|s| s.labels.iter_mut().find(|l| l.id == id)) {
                            l.name = n.trim().to_uppercase();
                        }
                    });
                }
            }
            return;
        }
        if let Some(Sel::Text(id)) = self.sel.first().cloned() {
            let sid = self.sheet;
            if let Some(l) = self.doc.sheet(sid).and_then(|s| s.texts.iter().find(|l| l.id == id)).cloned() {
                self.ui.text_b("Note", x, y + 10.0, 16.0, t.text);
                y += 30.0;
                let mut n = l.text.clone();
                let (_, sub) = self.ui.field("insp.tx", Rect::new(x, y, w, 28.0), &mut n, "");
                if sub && n != l.text {
                    self.edit("Edit note", |a| {
                        if let Some(l) = a.doc.sheet_mut(sid).and_then(|s| s.texts.iter_mut().find(|l| l.id == id)) {
                            l.text = n.clone();
                        }
                    });
                }
            }
            return;
        }
        if let Some(Sel::Wire(id)) = self.sel.first().cloned() {
            self.ui.text_b("Wire", x, y + 10.0, 16.0, t.text);
            y += 30.0;
            let n = self.d.net.wire_net.get(&id).cloned().unwrap_or_default();
            self.row_label(x, y, "Net");
            self.help_dot(x + 24.0, y, "Net");
            self.ui.text(&n, lx, y + 14.0, 12.5, t.text);
            y += 30.0;
            self.ui.para("To name this connection, use the Net label tool (N) and click on the wire end.", x, y, w, 12.0, t.text3);
            return;
        }
        // Nothing selected: overview
        if self.view == View::Sch {
            let sheet_name = self.doc.sheet(self.sheet).map(|s| s.name.clone()).unwrap_or_default();
            self.ui.text_b(&sheet_name, x, y + 10.0, 16.0, t.text);
            y += 28.0;
            let n = self.doc.components.iter().filter(|c| c.sheet == self.sheet && !c.designator.starts_with('#')).count();
            let wires = self.doc.sheet(self.sheet).map(|s| s.wires.len()).unwrap_or(0);
            self.ui.text(&format!("{} parts · {} wires · {} nets in project", n, wires, self.d.net.nets.len()), x, y + 8.0, 12.0, t.text2);
            y += 28.0;
            y += self.ui.para("Select a part to edit its name, value and footprint. Hover any tool on the left for an explanation.", x, y, w, 12.0, t.text3) + 12.0;
            self.ui.section(x, y + 6.0, w, "Next steps");
            y += 22.0;
            let steps: Vec<(&str, &str)> = vec![("Check the schematic", "sch.erc"), ("Renumber parts", "sch.annotate"), ("Send parts to the board", "pcb.update")];
            for (label, cmd) in steps {
                if self.ui.button(cmd, Rect::new(x, y, w, 30.0), label, false) {
                    self.run(cmd);
                }
                y += 36.0;
            }
        } else {
            let bb = self.doc.board.outline_box();
            self.ui.text_b("Board", x, y + 10.0, 16.0, t.text);
            y += 28.0;
            let cu = self.d.cu();
            let pct = if cu.total_nets == 0 { 100.0 } else { cu.routed_nets as f32 * 100.0 / cu.total_nets as f32 };
            let info = format!("{:.1} × {:.1} mm · {} copper layers", bb.w(), bb.h(), self.doc.board.copper().len());
            self.ui.text(&info, x, y + 8.0, 12.0, t.text2);
            y += 24.0;
            self.ui.text(&format!("Routing {:.0}% complete ({} connections left)", pct, cu.unrouted), x, y + 8.0, 12.0, t.text2);
            y += 18.0;
            self.ui.rrect(Rect::new(x, y + 4.0, w, 6.0), 3.0, t.panel2);
            self.ui.rrect(Rect::new(x, y + 4.0, w * pct / 100.0, 6.0), 3.0, t.accent);
            y += 22.0;
            self.ui.section(x, y + 6.0, w, "Design rules");
            self.help_dot(x + 100.0, y - 2.0, "Clearance");
            y += 22.0;
            let mut rules = self.doc.rules.clone();
            let mut changed = false;
            for (label, id, v) in [("Clearance", "r.cl", &mut rules.clearance), ("Track width", "r.tw", &mut rules.track_width), ("Via diameter", "r.vd", &mut rules.via_dia), ("Via hole", "r.vh", &mut rules.via_drill)] {
                self.row_label(x, y, label);
                if self.ui.num_field(id, Rect::new(lx, y, fw - 30.0, 28.0), v, &mut self.numbuf) {
                    changed = true;
                }
                self.ui.text("mm", lx + fw - 24.0, y + 14.0, 11.5, t.text3);
                y += 34.0;
            }
            if changed {
                self.edit("Change design rules", |a| a.doc.rules = rules);
            }
            y += 6.0;
            if self.ui.button("insp.place", Rect::new(x, y, w, 30.0), "Arrange parts on the board", false) {
                self.run("pcb.place");
            }
            y += 36.0;
            if self.ui.button("insp.gnd", Rect::new(x, y, w, 30.0), "Fill board with ground copper", false) {
                self.run("pcb.gnd_pour");
            }
        }
    }

    // ------------------------------------------------------------ issues

    pub fn panel_issues(&mut self, r: Rect) {
        let t = self.ui.t;
        let pad = 12.0;
        let x = r.x + pad;
        let w = r.w - 2.0 * pad;
        let mut y = r.y + 10.0;
        self.ui.drawn.insert("issues", true);
        let ne = self.d.erc.len();
        let nd = self.d.drc.len() + self.d.tips.len();
        let a = format!("All {}", ne + nd);
        let b = format!("Schematic {}", ne);
        let c = format!("Board {}", nd);
        if let Some(i) = self.ui.segmented(Rect::new(x, y, w, 28.0), &[&a, &b, &c], self.issue_filter) {
            self.issue_filter = i;
        }
        y += 36.0;
        let issues: Vec<crate::engine::checks::Issue> = self.issues().into_iter().cloned().collect();
        if issues.is_empty() {
            icons::draw(Icon::Check, vec2(r.x + r.w / 2.0, y + 40.0), 16.0, t.ok);
            self.ui.text_c("No problems found", r.x + r.w / 2.0, y + 76.0, 14.0, t.text);
            self.ui.text_c(if self.s.live_checks { "Checks run automatically as you edit." } else { "Live checks are off. Run a check from the toolbar." }, r.x + r.w / 2.0, y + 96.0, 12.0, t.text3);
            return;
        }
        let list = Rect::new(r.x, y, r.w, r.y + r.h - y);
        // Measure content height
        let mut heights = vec![];
        for i in &issues {
            let key = format!("{}{}", i.code, i.title);
            let open = self.issue_open.as_deref() == Some(key.as_str());
            let title_lines = self.ui.wrap(&i.title, w - 30.0, 12.5).len() as f32;
            let mut h = 14.0 + title_lines * 17.0;
            if open {
                h += self.ui.wrap(&i.explain, w - 30.0, 12.0).len() as f32 * 16.8 + self.ui.wrap(&format!("How to fix: {}", i.fix), w - 30.0, 12.0).len() as f32 * 16.8 + 52.0;
            }
            heights.push(h);
        }
        let total: f32 = heights.iter().sum();
        let off = self.ui.scroll_area("issues", list, total + 20.0);
        self.ui.clip(list);
        let mut yy = list.y - off;
        let mut act: Option<(crate::engine::checks::Issue, bool)> = None;
        for (k, i) in issues.iter().enumerate() {
            let h = heights[k];
            let key = format!("{}{}", i.code, i.title);
            let open = self.issue_open.as_deref() == Some(key.as_str());
            let rr = Rect::new(r.x + 6.0, yy, r.w - 14.0, h - 4.0);
            if yy + h > list.y && yy < list.y + list.h {
                let hov = self.ui.hover(rr);
                if open {
                    self.ui.rrect(rr, 6.0, t.panel2);
                    self.ui.rrect_line(rr, 6.0, 1.0, t.line);
                } else if hov {
                    self.ui.rrect(rr, 6.0, t.hover);
                }
                let col = match i.sev {
                    Severity::Error => t.error,
                    Severity::Warning => t.warn,
                    Severity::Tip => t.tip,
                };
                draw_circle(rr.x + 12.0, rr.y + 15.0, 4.0, col);
                let mut ty = rr.y + 15.0;
                for l in self.ui.wrap(&i.title, w - 30.0, 12.5) {
                    self.ui.text(&l, rr.x + 24.0, ty, 12.5, t.text);
                    ty += 17.0;
                }
                if open {
                    ty += 2.0;
                    for l in self.ui.wrap(&i.explain, w - 30.0, 12.0) {
                        self.ui.text(&l, rr.x + 24.0, ty, 12.0, t.text2);
                        ty += 16.8;
                    }
                    for l in self.ui.wrap(&format!("How to fix: {}", i.fix), w - 30.0, 12.0) {
                        self.ui.text(&l, rr.x + 24.0, ty, 12.0, t.accent);
                        ty += 16.8;
                    }
                    let by = ty + 2.0;
                    if i.at != Where::None && self.ui.button(&format!("show{}", k), Rect::new(rr.x + 24.0, by, 70.0, 26.0), "Show me", false) {
                        act = Some((i.clone(), false));
                    }
                    if let Some((label, _)) = &i.action {
                        let bw = self.ui.text_w(label, 13.0) + 24.0;
                        if self.ui.button(&format!("fix{}", k), Rect::new(rr.x + 100.0, by, bw, 26.0), label, true) {
                            act = Some((i.clone(), true));
                        }
                    }
                }
                if self.ui.clicked(Rect::new(rr.x, rr.y, rr.w, 24.0 + (self.ui.wrap(&i.title, w - 30.0, 12.5).len() as f32 - 1.0) * 17.0)) {
                    if open {
                        self.issue_open = None;
                    } else {
                        self.issue_open = Some(key.clone());
                        act = Some((i.clone(), false));
                    }
                }
            }
            yy += h;
        }
        self.ui.unclip();
        if let Some((i, fix)) = act {
            if fix {
                if let Some((_, f)) = i.action.clone() {
                    self.apply_fix(f);
                }
            } else {
                if i.at != Where::None {
                    self.goto(i.at, i.pos);
                }
                if !i.items.is_empty() {
                    self.sel = i.items.clone();
                }
            }
        }
        let _ = library::builtin_parts;
        let _ = footprint_catalog;
    }
}

/// IPC-2221 outer-layer current estimate for a track width (mm) and copper weight (oz).
pub fn trace_current(width_mm: f32, oz: f32) -> f32 {
    let w_mil = width_mm / 0.0254;
    let t_mil = 1.378 * oz;
    let area = w_mil * t_mil;
    0.048 * 10f32.powf(0.44) * area.powf(0.725)
}
