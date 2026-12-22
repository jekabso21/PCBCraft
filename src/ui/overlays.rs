//! Command palette, dialogs, onboarding tutorial and the script console.

use super::app::*;
use super::commands::{self, COMMANDS, GLOSSARY};
use super::icons::{self, Icon};
use super::kit::*;
use crate::engine::geom::*;
use crate::engine::library::{self, footprint_catalog, part_matches};
use crate::engine::model::*;
use crate::engine::ops;
use crate::engine::storage;
use crate::engine::templates;
use macroquad::prelude::*;

pub struct Step {
    pub title: &'static str,
    pub body: &'static str,
    pub anchor: &'static str,
}

pub const TUTORIAL: &[Step] = &[
    Step { title: "Welcome to your first board", body: "This project powers an LED from a 5 V connector. J1 brings power in, R1 limits the current and D1 lights up. Tutorials check your progress automatically — just follow along.", anchor: "" },
    Step { title: "Select a part", body: "Click the resistor R1 in the schematic. Its details appear in the Inspector on the right.", anchor: "" },
    Step { title: "Change its value", body: "In the Inspector, change R1's value from 330 to 470 and press Enter. A bigger resistor makes the LED a little dimmer and safer.", anchor: "panel.inspector" },
    Step { title: "Check the schematic", body: "Run the schematic check (the lightning button on the left, or Shift+E). It looks for mistakes like pins that are not connected.", anchor: "sch.erc" },
    Step { title: "Go to the board", body: "Open the Board tab at the top. The parts are already placed; thin white ratsnest lines show which pads still need copper.", anchor: "tab.view.pcb" },
    Step { title: "Draw your first track", body: "Pick the Track tool (T). Click a pad at one end of a white line, then click the pad at the other end. The track takes the right net automatically.", anchor: "tool.track" },
    Step { title: "Route the rest", body: "Draw tracks for every remaining white line. If you make a mistake, Ctrl+Z undoes it.", anchor: "tool.track" },
    Step { title: "Check the board", body: "Run the board check (the shield button, or Shift+D). It verifies spacing, widths and that everything is connected.", anchor: "pcb.drc" },
    Step { title: "See it in 3D", body: "Open the 3D tab to see your assembled board. Drag to orbit, scroll to zoom, try another solder mask colour.", anchor: "tab.view.3d" },
    Step { title: "Make the factory files", body: "Open Manufacture, review the readiness list and click Export. You get Gerbers, drill file, parts list and placement files.", anchor: "tab.view.mfg" },
];

impl App {
    fn tutorial_done(&self, step: usize) -> Option<bool> {
        let r1 = self.doc.comp_by_ref("R1");
        Some(match step {
            0 => return None,
            1 => r1.map(|c| self.sel.contains(&Sel::Comp(c.id))).unwrap_or(false),
            2 => r1.map(|c| c.value != "330").unwrap_or(false),
            3 => self.ran.contains("sch.erc"),
            4 => self.view == View::Pcb,
            5 => self.d.cu().unrouted < 3 || self.doc.board.tracks.len() > 0 && self.d.cu().unrouted < self.tut_start_unrouted,
            6 => self.d.cu().unrouted == 0,
            7 => self.ran.contains("pcb.drc"),
            8 => self.view == View::D3,
            9 => self.export_result.is_some(),
            _ => return None,
        })
    }

    pub fn draw_tutorial(&mut self) {
        let Some((step, min)) = self.tutorial else { return };
        if self.screen != Screen::Editor {
            return;
        }
        let t = self.ui.t;
        if step >= TUTORIAL.len() {
            let r = Rect::new(self.canvas.x + 16.0, self.canvas.y + self.canvas.h - 150.0, 360.0, 134.0);
            self.ui.overlay(r);
            self.ui.rrect(Rect::new(r.x, r.y + 3.0, r.w, r.h), 10.0, Color::new(0.0, 0.0, 0.0, 0.25));
            self.ui.rrect(r, 10.0, t.raised);
            self.ui.rrect_line(r, 10.0, 1.0, t.accent);
            self.ui.text_b("You designed a PCB!", r.x + 18.0, r.y + 26.0, 16.0, t.text);
            self.ui.para("From here: try the 555 example, place parts from the Library, or switch to Pro mode for stackups, net classes and scripting.", r.x + 18.0, r.y + 42.0, r.w - 36.0, 12.5, t.text2);
            if self.ui.button("tut.close", Rect::new(r.x + r.w - 98.0, r.y + r.h - 40.0, 80.0, 28.0), "Close", true) {
                self.tutorial = None;
            }
            return;
        }
        if step == 5 && self.tut_start_unrouted == 0 {
            self.tut_start_unrouted = self.d.cu().unrouted.max(1);
        }
        let s = &TUTORIAL[step];
        let done = self.tutorial_done(step);
        if done == Some(true) && !min {
            // Advance automatically after a short moment.
            if self.tut_done_at.is_none() {
                self.tut_done_at = Some(self.ui.inp.time);
            }
        }
        if let Some(t0) = self.tut_done_at {
            if self.ui.inp.time - t0 > 0.9 {
                self.tut_done_at = None;
                self.tutorial = Some((step + 1, min));
                return;
            }
        }
        // Pulse the anchor
        if let Some(a) = self.ui.anchors.get(s.anchor).copied() {
            if done != Some(true) {
                let p = 0.5 + 0.5 * (self.ui.inp.time as f32 * 4.0).sin();
                self.ui.rrect_line(Rect::new(a.x - 3.0 - p * 2.0, a.y - 3.0 - p * 2.0, a.w + 6.0 + p * 4.0, a.h + 6.0 + p * 4.0), 8.0, 2.0, alpha(t.warn, 0.9));
            }
        }
        let w = 370.0;
        if min {
            let r = Rect::new(self.canvas.x + 16.0, self.canvas.y + self.canvas.h - 52.0, 250.0, 36.0);
            self.ui.overlay(r);
            self.ui.rrect(r, 8.0, t.raised);
            self.ui.rrect_line(r, 8.0, 1.0, t.line);
            self.ui.text(&format!("Tutorial · step {} of {}", step + 1, TUTORIAL.len()), r.x + 12.0, r.y + 18.0, 12.5, t.text);
            if self.ui.ghost_button(Rect::new(r.x + r.w - 70.0, r.y + 4.0, 64.0, 28.0), "Expand", t.accent) {
                self.tutorial = Some((step, false));
            }
            return;
        }
        let body_h = self.ui.wrap(s.body, w - 36.0, 12.5).len() as f32 * 17.5;
        let h = 108.0 + body_h;
        let r = Rect::new(self.canvas.x + 16.0, self.canvas.y + self.canvas.h - h - 16.0, w, h);
        self.ui.overlay(r);
        self.ui.rrect(Rect::new(r.x, r.y + 3.0, r.w, r.h), 10.0, Color::new(0.0, 0.0, 0.0, 0.25));
        self.ui.rrect(r, 10.0, t.raised);
        self.ui.rrect_line(r, 10.0, 1.0, t.line);
        self.ui.text(&format!("TUTORIAL · {} / {}", step + 1, TUTORIAL.len()), r.x + 18.0, r.y + 20.0, 11.0, t.accent);
        for i in 0..TUTORIAL.len() {
            draw_circle(r.x + r.w - 150.0 + i as f32 * 12.0, r.y + 20.0, 3.0, if i < step { t.accent } else if i == step { t.text } else { t.line });
        }
        self.ui.text_b(s.title, r.x + 18.0, r.y + 44.0, 15.0, t.text);
        self.ui.para(s.body, r.x + 18.0, r.y + 56.0, w - 36.0, 12.5, t.text2);
        let by = r.y + r.h - 40.0;
        match done {
            Some(true) => {
                icons::draw(Icon::Check, vec2(r.x + 26.0, by + 14.0), 7.0, t.ok);
                self.ui.text("Done!", r.x + 40.0, by + 14.0, 12.5, t.ok);
            }
            Some(false) => {
                self.ui.text("Waiting for you…", r.x + 18.0, by + 14.0, 12.0, t.text3);
            }
            None => {}
        }
        if self.ui.ghost_button(Rect::new(r.x + r.w - 236.0, by, 70.0, 28.0), "Hide", t.text3) {
            self.tutorial = Some((step, true));
        }
        if step > 0 && self.ui.ghost_button(Rect::new(r.x + r.w - 162.0, by, 64.0, 28.0), "Back", t.text2) {
            self.tutorial = Some((step - 1, false));
        }
        let next = if done.is_none() { "Next" } else { "Skip" };
        if self.ui.button("tut.next", Rect::new(r.x + r.w - 92.0, by, 74.0, 28.0), next, done.is_none()) {
            self.tutorial = Some((step + 1, false));
        }
    }

    // ------------------------------------------------------------ palette

    pub fn draw_palette(&mut self) {
        let Some((mut q, mut idx)) = self.palette.clone() else { return };
        let t = self.ui.t;
        let sw = screen_width();
        let sh = screen_height();
        self.ui.overlay(Rect::new(0.0, 0.0, sw, sh));
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.35));
        let w = 620.0f32.min(sw - 40.0);
        let r = Rect::new((sw - w) / 2.0, 80.0, w, 440.0);
        self.ui.rrect(Rect::new(r.x, r.y + 4.0, r.w, r.h), 12.0, Color::new(0.0, 0.0, 0.0, 0.3));
        self.ui.rrect(r, 12.0, t.raised);
        self.ui.rrect_line(r, 12.0, 1.0, t.line);
        if self.ui.focus.is_none() {
            self.ui.focus = Some("palette".into());
        }
        let fr = Rect::new(r.x + 12.0, r.y + 12.0, r.w - 24.0, 40.0);
        let (ch, _) = self.ui.field("palette", fr, &mut q, "Type a command, part, designator or net…");
        if ch {
            idx = 0;
        }
        // Results
        #[derive(Clone)]
        enum Hit {
            Cmd(&'static str),
            Part(String),
            Comp(Id),
            Net(String),
            Term(&'static str, &'static str),
        }
        let ql = q.to_lowercase();
        let words: Vec<&str> = ql.split_whitespace().collect();
        let mut hits: Vec<(Hit, String, String, String)> = vec![];
        for c in COMMANDS {
            let hay = format!("{} {} {} {}", c.title, c.desc, c.group, c.id).to_lowercase();
            if words.iter().all(|w| hay.contains(w)) {
                let enabled = self.cmd_enabled(c.id);
                let sub = if !enabled && c.pro && !self.s.pro { "Pro mode".to_string() } else { c.group.to_string() };
                hits.push((Hit::Cmd(c.id), c.title.to_string(), sub, commands::pretty(&self.key_for(c.id))));
            }
        }
        if !q.trim().is_empty() && self.screen == Screen::Editor {
            for c in &self.doc.components {
                if c.designator.to_lowercase().starts_with(&ql) || c.value.to_lowercase() == ql {
                    hits.insert(0, (Hit::Comp(c.id), format!("Go to {}", c.designator), c.value.clone(), String::new()));
                }
            }
            for n in &self.d.net.nets {
                if n.name.to_lowercase().contains(&ql) {
                    hits.push((Hit::Net(n.name.clone()), format!("Highlight net {}", n.name), format!("{} pins", n.pins.len()), String::new()));
                }
            }
            for p in self.lib.parts.iter().chain(self.user_parts.iter()) {
                if part_matches(p, &q) {
                    hits.push((Hit::Part(p.id.clone()), format!("Place {}", p.name), format!("{} · {}", p.value, p.package), String::new()));
                }
            }
        }
        if !q.trim().is_empty() {
            for (k, d) in GLOSSARY {
                if k.to_lowercase().contains(&ql) {
                    hits.push((Hit::Term(k, d), format!("What is “{}”?", k), "Explain".into(), String::new()));
                }
            }
        }
        hits.truncate(60);
        let inp = self.ui.inp.clone();
        if inp.key(KeyCode::Down) {
            idx = (idx + 1).min(hits.len().saturating_sub(1));
        }
        if inp.key(KeyCode::Up) {
            idx = idx.saturating_sub(1);
        }
        let list = Rect::new(r.x + 8.0, r.y + 60.0, r.w - 16.0, r.h - 68.0);
        let rh = 38.0;
        let first = if idx as f32 * rh > list.h - rh { ((idx as f32 * rh - (list.h - rh)) / rh).ceil() as usize } else { 0 };
        let mut chosen: Option<Hit> = None;
        self.ui.clip(list);
        for (i, (hit, title, sub, key)) in hits.iter().enumerate().skip(first) {
            let rr = Rect::new(list.x, list.y + (i - first) as f32 * rh, list.w, rh - 2.0);
            if rr.y > list.y + list.h {
                break;
            }
            let on = i == idx;
            let hov = self.ui.hover(rr);
            if on || hov {
                self.ui.rrect(rr, 6.0, if on { alpha(t.accent, 0.16) } else { t.hover });
            }
            let icon = match hit {
                Hit::Cmd(_) => Icon::Zap,
                Hit::Part(_) => Icon::Part,
                Hit::Comp(_) => Icon::Search,
                Hit::Net(_) => Icon::Highlight,
                Hit::Term(..) => Icon::Help,
            };
            icons::draw(icon, vec2(rr.x + 18.0, rr.y + rr.h / 2.0), 7.0, t.text3);
            let dim = matches!(hit, Hit::Cmd(id) if !self.cmd_enabled(id));
            self.ui.text(title, rr.x + 36.0, rr.y + rr.h / 2.0, 13.5, if dim { t.text3 } else { t.text });
            self.ui.text(sub, rr.x + 44.0 + self.ui.text_w(title, 13.5), rr.y + rr.h / 2.0, 12.0, t.text3);
            if !key.is_empty() {
                let kw = self.ui.text_w(key, 11.5) + 12.0;
                self.ui.rrect(Rect::new(rr.x + rr.w - kw - 10.0, rr.y + 9.0, kw, 20.0), 4.0, t.panel2);
                self.ui.text(key, rr.x + rr.w - kw - 4.0, rr.y + 19.0, 11.5, t.text2);
            }
            if hov && inp.pressed[0] {
                chosen = Some(hit.clone());
            }
        }
        self.ui.unclip();
        if hits.is_empty() {
            self.ui.text_c("No matches. Try fewer words.", r.x + r.w / 2.0, r.y + 100.0, 13.0, t.text3);
        }
        if inp.key(KeyCode::Enter) || inp.key(KeyCode::KpEnter) {
            chosen = hits.get(idx).map(|h| h.0.clone());
        }
        if inp.pressed[0] && !r.contains(inp.mouse) {
            self.palette = None;
            self.ui.focus = None;
            return;
        }
        if inp.key(KeyCode::Escape) {
            self.palette = None;
            self.ui.focus = None;
            return;
        }
        self.palette = Some((q, idx));
        if let Some(h) = chosen {
            self.palette = None;
            self.ui.focus = None;
            match h {
                Hit::Cmd(id) => self.run(id),
                Hit::Part(id) => self.start_place(&id),
                Hit::Comp(id) => {
                    if let Some(c) = self.doc.comp(id) {
                        let (s, p, pcb) = (c.sheet, c.pos, c.pcb.as_ref().map(|x| x.pos));
                        self.sel = vec![Sel::Comp(id)];
                        if self.view == View::Pcb {
                            if let Some(pp) = pcb {
                                self.goto(crate::engine::checks::Where::Board, pp);
                            }
                        } else {
                            self.goto(crate::engine::checks::Where::Sheet(s), p);
                        }
                    }
                }
                Hit::Net(n) => self.highlight_net = Some(n),
                Hit::Term(k, _) => self.modal = Some(Modal::Glossary { q: k.to_string() }),
            }
        }
    }

    // ------------------------------------------------------------ modals

    fn modal_frame(&mut self, title: &str, w: f32, h: f32) -> (Rect, bool) {
        let t = self.ui.t;
        let sw = screen_width();
        let sh = screen_height();
        self.ui.overlay(Rect::new(0.0, 0.0, sw, sh));
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.45));
        let w = w.min(sw - 40.0);
        let h = h.min(sh - 40.0);
        let r = Rect::new((sw - w) / 2.0, (sh - h) / 2.0, w, h);
        self.ui.rrect(Rect::new(r.x, r.y + 4.0, r.w, r.h), 12.0, Color::new(0.0, 0.0, 0.0, 0.3));
        self.ui.rrect(r, 12.0, t.raised);
        self.ui.rrect_line(r, 12.0, 1.0, t.line);
        self.ui.text_b(title, r.x + 22.0, r.y + 28.0, 17.0, t.text);
        let close = self.ui.icon_button(Rect::new(r.x + r.w - 42.0, r.y + 12.0, 30.0, 30.0), Icon::Close, false, "Close", "", "Esc");
        (Rect::new(r.x + 22.0, r.y + 54.0, r.w - 44.0, r.h - 70.0), close)
    }

    pub fn draw_modal(&mut self) {
        let Some(m) = self.modal.take() else { return };
        let t = self.ui.t;
        let keep = match m {
            Modal::Welcome => {
                let (c, close) = self.modal_frame("Welcome to CADCraft", 620.0, 400.0);
                let mut y = c.y;
                y += self.ui.para("Design circuits and printed circuit boards — from first LED to multilayer boards. Tell us where you are starting from and the interface adapts. You can change this any time in the top bar.", c.x, y, c.w, 13.0, t.text2) + 16.0;
                let bw = (c.w - 12.0) / 2.0;
                let mut keep = !close;
                for (i, (title, body)) in [("I'm new to PCB design", "Simple tools, plain-language guidance and a 10-minute tutorial that builds a real board."), ("I've designed boards before", "Everything visible: stackups, net classes, length matching, batch editing and scripting.")].iter().enumerate() {
                    let rr = Rect::new(c.x + i as f32 * (bw + 12.0), y, bw, 150.0);
                    let h = self.ui.hover(rr);
                    self.ui.rrect(rr, 10.0, if h { t.hover } else { t.panel2 });
                    self.ui.rrect_line(rr, 10.0, 1.0, if h { t.accent } else { t.line });
                    icons::draw(if i == 0 { Icon::Play } else { Icon::Script }, vec2(rr.x + 26.0, rr.y + 28.0), 9.0, t.accent);
                    self.ui.text_b(title, rr.x + 18.0, rr.y + 62.0, 14.0, t.text);
                    self.ui.para(body, rr.x + 18.0, rr.y + 76.0, rr.w - 36.0, 12.0, t.text2);
                    if self.ui.clicked(rr) {
                        self.s.pro = i == 1;
                        self.s.onboarded = true;
                        self.s.save();
                        keep = false;
                        if i == 0 {
                            self.run("help.tutorial");
                        }
                    }
                }
                y += 170.0;
                self.ui.text("Theme", c.x, y + 14.0, 13.0, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + 60.0, y, 200.0, 28.0), &["Dark", "Light"], (!self.s.dark) as usize) {
                    if (i == 0) != self.s.dark {
                        self.run("view.theme");
                    }
                }
                if !keep {
                    self.s.onboarded = true;
                    self.s.save();
                } else if self.modal.is_none() {
                    self.modal = Some(Modal::Welcome);
                }
                return;
            }
            Modal::NewProject { mut name, mut template, mut w, mut h, mut layers, mut pro } => {
                let (c, close) = self.modal_frame("New project", 640.0, 560.0);
                let mut y = c.y;
                self.ui.text("Name", c.x, y + 14.0, 13.0, t.text2);
                self.ui.field("np.name", Rect::new(c.x + 110.0, y, c.w - 110.0, 30.0), &mut name, "My board");
                y += 44.0;
                self.ui.text("Start from", c.x, y + 8.0, 13.0, t.text2);
                for (i, tp) in templates::templates().iter().enumerate() {
                    let rr = Rect::new(c.x + 110.0, y, c.w - 110.0, 50.0);
                    let on = template == i;
                    if on {
                        self.ui.rrect(rr, 8.0, alpha(t.accent, 0.12));
                        self.ui.rrect_line(rr, 8.0, 1.0, alpha(t.accent, 0.6));
                    } else if self.ui.hover(rr) {
                        self.ui.rrect(rr, 8.0, t.hover);
                    }
                    draw_circle_lines(rr.x + 16.0, rr.y + 25.0, 6.0, 1.5, if on { t.accent } else { t.text3 });
                    if on {
                        draw_circle(rr.x + 16.0, rr.y + 25.0, 3.0, t.accent);
                    }
                    self.ui.text_b(tp.name, rr.x + 32.0, rr.y + 17.0, 13.5, t.text);
                    self.ui.text(tp.blurb, rr.x + 32.0, rr.y + 35.0, 11.5, t.text3);
                    if self.ui.clicked(rr) {
                        template = i;
                    }
                    y += 54.0;
                }
                y += 8.0;
                let blank = templates::templates()[template].id == "blank";
                if blank {
                    self.ui.text("Board size", c.x, y + 14.0, 13.0, t.text2);
                    let presets = [("Small 30×20", 30.0, 20.0), ("Medium 50×40", 50.0, 40.0), ("Large 100×80", 100.0, 80.0)];
                    let cur = presets.iter().position(|p| p.1 == w && p.2 == h).unwrap_or(3);
                    let names: Vec<&str> = presets.iter().map(|p| p.0).collect();
                    if let Some(i) = self.ui.segmented(Rect::new(c.x + 110.0, y, c.w - 110.0, 30.0), &names, cur) {
                        w = presets[i].1;
                        h = presets[i].2;
                    }
                    y += 40.0;
                    self.ui.text("Copper layers", c.x, y + 14.0, 13.0, t.text2);
                    if let Some(i) = self.ui.segmented(Rect::new(c.x + 110.0, y, 220.0, 30.0), &["2 (recommended)", "4"], if layers == 4 { 1 } else { 0 }) {
                        layers = if i == 1 { 4 } else { 2 };
                    }
                    y += 40.0;
                }
                self.ui.text("Experience", c.x, y + 14.0, 13.0, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + 110.0, y, 220.0, 30.0), &["Beginner", "Pro"], pro as usize) {
                    pro = i == 1;
                }
                let by = c.y + c.h - 34.0;
                let create = self.ui.button("np.create", Rect::new(c.x + c.w - 150.0, by, 150.0, 34.0), "Create project", true) || (self.ui.inp.key(KeyCode::Enter) && !self.ui.typing());
                if self.ui.button("np.cancel", Rect::new(c.x + c.w - 260.0, by, 100.0, 34.0), "Cancel", false) || close {
                    false
                } else if create {
                    let tid = templates::templates()[template].id;
                    if pro != self.s.pro {
                        self.s.pro = pro;
                        self.s.save();
                    }
                    let nm = if name.trim().is_empty() { "Untitled".to_string() } else { name.trim().to_string() };
                    if tid == "blank" {
                        let doc = Document::new(&nm, w, h, layers);
                        let path = storage::project_path(&nm);
                        self.open_doc(doc, Some(path));
                        self.dirty = true;
                    } else {
                        self.new_from_template(tid, &nm);
                    }
                    false
                } else {
                    self.modal = Some(Modal::NewProject { name, template, w, h, layers, pro });
                    return;
                }
            }
            Modal::Recovery { path } => {
                let (c, close) = self.modal_frame("Recover unsaved work?", 520.0, 220.0);
                self.ui.para("CADCraft found autosaved changes that are newer than the last save — probably from a crash or a closed window.", c.x, c.y, c.w, 13.0, t.text2);
                let by = c.y + c.h - 34.0;
                let mut keep = !close;
                if self.ui.button("rec.yes", Rect::new(c.x + c.w - 200.0, by, 200.0, 34.0), "Open recovered version", true) {
                    let auto = storage::autosave_path(&path);
                    match storage::load(&auto) {
                        Ok(d) => {
                            self.open_doc(d, Some(path.clone()));
                            self.dirty = true;
                        }
                        Err(e) => self.toast(&e, t.error),
                    }
                    keep = false;
                }
                if self.ui.button("rec.no", Rect::new(c.x + c.w - 370.0, by, 160.0, 34.0), "Open last saved", false) {
                    let _ = std::fs::remove_file(storage::autosave_path(&path));
                    self.open_path(path.clone());
                    keep = false;
                }
                if keep {
                    self.modal = Some(Modal::Recovery { path });
                    return;
                }
                false
            }
            Modal::Import { mut path, found } => {
                let shown = found.len().min(6);
                let h = 250.0 + if shown > 0 { 30.0 + shown as f32 * 40.0 } else { 0.0 };
                let (c, close) = self.modal_frame("Import a project", 660.0, h);
                let mut y = c.y;
                y += self.ui.para("Bring in a whole KiCad project — schematic sheets and board together — or a CADCraft project file. Paste a path, pick a project below, or drop the file onto this window. Your original files are only read, never changed.", c.x, y, c.w, 13.0, t.text2) + 12.0;
                let (_, sub) = self.ui.field("imp.path", Rect::new(c.x, y, c.w, 32.0), &mut path, "C:\\Users\\you\\Documents\\KiCad\\my-board\\my-board.kicad_pro");
                y += 40.0;
                self.ui.text("Accepts .kicad_pro, .kicad_sch, .kicad_pcb (KiCad 6 or newer), a folder holding them, or .cadcraft.json", c.x, y + 8.0, 12.0, t.text3);
                y += 28.0;
                let mut pick: Option<std::path::PathBuf> = None;
                if shown > 0 {
                    self.ui.text_b("KiCad projects found on this computer", c.x, y + 10.0, 13.0, t.text);
                    y += 26.0;
                    for (i, p) in found.iter().take(shown).enumerate() {
                        let r = Rect::new(c.x, y, c.w, 36.0);
                        let hov = self.ui.hover(r);
                        self.ui.rrect(r, 6.0, if hov { t.hover } else { t.panel });
                        let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        self.ui.text_b(&name, r.x + 12.0, r.y + 12.0, 13.0, t.text);
                        let folder = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
                        self.ui.text(&self.ui.ellipsize(&folder, 12.0, r.w - 24.0), r.x + 12.0, r.y + 27.0, 11.0, t.text3);
                        if self.ui.clicked(r) {
                            pick = Some(p.clone());
                        }
                        let _ = i;
                        y += 40.0;
                    }
                }
                let by = c.y + c.h - 34.0;
                if self.ui.button("imp.go", Rect::new(c.x + c.w - 120.0, by, 120.0, 34.0), "Import", true) || sub {
                    pick = Some(std::path::PathBuf::from(path.trim().trim_matches('"')));
                }
                if let Some(p) = pick {
                    if p.as_os_str().is_empty() {
                        self.toast("Paste a path first, or pick a project from the list.", t.warn);
                        self.modal = Some(Modal::Import { path, found });
                        return;
                    }
                    if let Err(e) = self.import_path(&p) {
                        self.toast(&e, t.error);
                        self.modal = Some(Modal::Import { path, found });
                        return;
                    }
                    // import_path may have opened the import report; keep it.
                    return;
                } else if close || self.ui.button("imp.cancel", Rect::new(c.x + c.w - 230.0, by, 100.0, 34.0), "Cancel", false) {
                    false
                } else {
                    self.modal = Some(Modal::Import { path, found });
                    return;
                }
            }
            Modal::Report { title, lines } => {
                let w = 680.0;
                let est: f32 = lines.iter().map(|l| if l.is_empty() { 10.0 } else { 20.0 * (self.ui.text_w(l, 13.0) / (w - 48.0)).ceil().max(1.0) + 4.0 }).sum();
                let (c, close) = self.modal_frame(&title, w, (est + 140.0).min(screen_height() - 80.0));
                let mut y = c.y;
                for (i, l) in lines.iter().enumerate() {
                    if l.is_empty() {
                        y += 10.0;
                        continue;
                    }
                    let col = if i == 0 { t.text } else if l.starts_with('•') { t.text2 } else { t.text2 };
                    y += self.ui.para(l, c.x, y, c.w, 13.0, col) + 4.0;
                    if y > c.y + c.h - 50.0 {
                        break;
                    }
                }
                let keep = !close && !self.ui.button("rep.ok", Rect::new(c.x + c.w - 120.0, c.y + c.h - 34.0, 120.0, 34.0), "Start editing", true);
                if keep {
                    self.modal = Some(Modal::Report { title, lines });
                }
                return;
            }
            Modal::Diff { title, lines } => {
                let (c, close) = self.modal_frame(&title, 560.0, 200.0 + lines.len() as f32 * 24.0);
                let mut y = c.y;
                for l in &lines {
                    let col = if l.starts_with('+') { t.ok } else if l.starts_with('−') { t.error } else { t.text };
                    y += self.ui.para(l, c.x, y, c.w, 13.0, col) + 4.0;
                }
                let keep = !close && !self.ui.button("diff.ok", Rect::new(c.x + c.w - 100.0, c.y + c.h - 34.0, 100.0, 34.0), "Close", true);
                if keep {
                    self.modal = Some(Modal::Diff { title, lines });
                }
                return;
            }
            Modal::Glossary { mut q } => {
                let (c, close) = self.modal_frame("Explain a term", 640.0, 560.0);
                self.ui.field("glo.q", Rect::new(c.x, c.y, c.w, 32.0), &mut q, "Search: via, clearance, footprint…");
                let ql = q.to_lowercase();
                let list = Rect::new(c.x, c.y + 44.0, c.w, c.h - 44.0);
                let entries: Vec<_> = GLOSSARY.iter().filter(|(k, d)| ql.is_empty() || k.to_lowercase().contains(&ql) || d.to_lowercase().contains(&ql)).collect();
                let off = self.ui.scroll_area("glo", list, entries.len() as f32 * 64.0);
                self.ui.clip(list);
                let mut y = list.y - off;
                for (k, d) in entries {
                    self.ui.text_b(k, c.x, y + 10.0, 14.0, t.text);
                    let h = self.ui.para(d, c.x, y + 20.0, c.w, 12.5, t.text2);
                    y += h + 32.0;
                }
                self.ui.unclip();
                if !close {
                    self.modal = Some(Modal::Glossary { q });
                }
                return;
            }
            Modal::Settings { rebinding } => {
                let (c, close) = self.modal_frame("Settings", 760.0, 640.0);
                let mut y = c.y;
                let lw = 150.0;
                self.ui.text("Theme", c.x, y + 14.0, 13.0, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + lw, y, 200.0, 28.0), &["Dark", "Light"], (!self.s.dark) as usize) {
                    if (i == 0) != self.s.dark {
                        self.run("view.theme");
                    }
                }
                y += 36.0;
                self.ui.text("Experience level", c.x, y + 14.0, 13.0, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + lw, y, 200.0, 28.0), &["Beginner", "Pro"], self.s.pro as usize) {
                    if (i == 1) != self.s.pro {
                        self.run("view.mode");
                    }
                }
                y += 36.0;
                self.ui.text("Board units", c.x, y + 14.0, 13.0, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + lw, y, 200.0, 28.0), &["Millimetres", "Mils"], self.s.mil as usize) {
                    self.s.mil = i == 1;
                    self.s.save();
                }
                y += 36.0;
                self.ui.text("Autosave", c.x, y + 14.0, 13.0, t.text2);
                let opts = [15u32, 30, 60, 300];
                let cur = opts.iter().position(|o| *o == self.s.autosave_secs).unwrap_or(1);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + lw, y, 300.0, 28.0), &["15 s", "30 s", "1 min", "5 min"], cur) {
                    self.s.autosave_secs = opts[i];
                    self.s.save();
                }
                y += 38.0;
                let mut v = self.s.live_checks;
                if self.ui.checkbox(Rect::new(c.x, y, 300.0, 24.0), "Check the design while I edit", &mut v) {
                    self.s.live_checks = v;
                    self.s.save();
                    self.touch();
                }
                let mut v = self.s.show_hints;
                if self.ui.checkbox(Rect::new(c.x + 330.0, y, 300.0, 24.0), "Show tool hints in the status bar", &mut v) {
                    self.s.show_hints = v;
                    self.s.save();
                }
                y += 40.0;
                self.ui.section(c.x, y, c.w, "Keyboard shortcuts — click a shortcut to change it");
                if self.ui.ghost_button(Rect::new(c.x + c.w - 120.0, y - 12.0, 120.0, 24.0), "Reset all", t.text2) {
                    self.s.keys.clear();
                    self.s.save();
                }
                y += 16.0;
                let list = Rect::new(c.x, y, c.w, c.y + c.h - y);
                let rh = 28.0;
                let cmds: Vec<&commands::Cmd> = COMMANDS.iter().filter(|c| self.s.pro || !c.pro).collect();
                let off = self.ui.scroll_area("keys", list, cmds.len() as f32 * rh);
                self.ui.clip(list);
                let mut new_rebind = rebinding.clone();
                for (i, cmd) in cmds.iter().enumerate() {
                    let yy = list.y + i as f32 * rh - off;
                    if yy + rh < list.y || yy > list.y + list.h {
                        continue;
                    }
                    self.ui.text(cmd.title, c.x + 4.0, yy + 14.0, 12.5, t.text);
                    self.ui.text(cmd.group, c.x + 330.0, yy + 14.0, 11.5, t.text3);
                    let kr = Rect::new(c.x + c.w - 170.0, yy + 2.0, 160.0, 24.0);
                    let waiting = rebinding.as_deref() == Some(cmd.id);
                    let k = commands::pretty(&self.key_for(cmd.id));
                    let label = if waiting { "Press keys… (Esc cancels)".to_string() } else if k.is_empty() { "—".to_string() } else { k };
                    if self.ui.ghost_button(kr, &label, if waiting { t.accent } else { t.text2 }) {
                        new_rebind = Some(cmd.id.to_string());
                    }
                }
                self.ui.unclip();
                if !close {
                    self.modal = Some(Modal::Settings { rebinding: new_rebind });
                }
                return;
            }
            Modal::Stackup => {
                let (c, close) = self.modal_frame("Layer stackup & controlled impedance", 720.0, 600.0);
                let mut y = c.y;
                self.ui.para("Each copper layer is separated by insulating dielectric. Its thickness and material (Er) set the impedance of fast signals.", c.x, y, c.w, 12.5, t.text2);
                y += 40.0;
                let cols = [("Layer", 0.0), ("Copper (oz)", 0.3), ("Dielectric below (mm)", 0.5), ("Er", 0.78)];
                for (n, f) in cols {
                    self.ui.text_b(n, c.x + c.w * f, y + 10.0, 12.0, t.text2);
                }
                y += 24.0;
                let mut stack = self.doc.board.stack.clone();
                let mut changed = false;
                for (i, l) in stack.iter_mut().enumerate() {
                    self.ui.text(&l.name, c.x, y + 14.0, 13.0, t.text);
                    changed |= self.ui.num_field(&format!("st.oz{}", i), Rect::new(c.x + c.w * 0.3, y, 90.0, 28.0), &mut l.copper_oz, &mut self.numbuf);
                    let last = i + 1 == self.doc.board.stack.len();
                    if !last {
                        changed |= self.ui.num_field(&format!("st.d{}", i), Rect::new(c.x + c.w * 0.5, y, 110.0, 28.0), &mut l.dielectric_mm, &mut self.numbuf);
                        changed |= self.ui.num_field(&format!("st.er{}", i), Rect::new(c.x + c.w * 0.78, y, 80.0, 28.0), &mut l.er, &mut self.numbuf);
                    }
                    y += 34.0;
                }
                if changed {
                    let total: f32 = stack.iter().map(|l| l.dielectric_mm + ops::copper_mm(l.copper_oz)).sum();
                    self.edit("Edit stackup", |a| {
                        a.doc.board.stack = stack.clone();
                        a.doc.board.thickness = total;
                    });
                }
                let total: f32 = self.doc.board.stack.iter().map(|l| l.dielectric_mm + ops::copper_mm(l.copper_oz)).sum();
                self.ui.text(&format!("Total thickness ≈ {:.2} mm", total), c.x, y + 12.0, 12.5, t.text2);
                y += 40.0;
                self.ui.section(c.x, y, c.w, "Impedance calculator (outer-layer microstrip, IPC-2141)");
                y += 18.0;
                let top = self.doc.board.stack.first().cloned();
                if let Some(top) = top {
                    let h = top.dielectric_mm;
                    let tc = ops::copper_mm(top.copper_oz);
                    let mut target = self.numbuf.get("imp.z").and_then(|s| s.parse().ok()).unwrap_or(50.0f32);
                    self.ui.text("Target Z0 (Ω)", c.x, y + 14.0, 13.0, t.text2);
                    if self.ui.num_field("imp.zf", Rect::new(c.x + 130.0, y, 90.0, 28.0), &mut target, &mut self.numbuf) {
                        self.numbuf.insert("imp.z".into(), target.to_string());
                    }
                    let wdt = ops::microstrip_width(target, h, tc, top.er);
                    self.ui.text_b(&format!("→ track width {:.3} mm", wdt), c.x + 240.0, y + 14.0, 13.5, t.accent);
                    y += 36.0;
                    self.ui.para(&format!("Using {:.3} mm dielectric, Er {:.1}, {:.0} µm copper. For a 90 Ω USB differential pair route two such tracks side by side with a gap of about 2× the dielectric height and equal length.", h, top.er, tc * 1000.0), c.x, y, c.w, 12.0, t.text3);
                    y += 44.0;
                    if self.ui.button("imp.class", Rect::new(c.x, y, 300.0, 30.0), "Create a 'Controlled 50 Ω' net class", false) {
                        let w = wdt;
                        self.edit("Add impedance net class", |a| {
                            a.doc.rules.classes.push(NetClass { name: format!("Controlled {:.0} Ω", target), patterns: vec!["USB*".into(), "RF*".into()], track_width: w, clearance: a.doc.rules.clearance * 2.0, target_length: 0.0, length_tolerance: 0.0 });
                        });
                        self.toast("Net class added — edit which nets it covers in Design rules.", t.ok);
                    }
                }
                if !close {
                    self.modal = Some(Modal::Stackup);
                }
                return;
            }
            Modal::Rules => {
                let (c, close) = self.modal_frame("Design rules & net classes", 820.0, 640.0);
                let mut y = c.y;
                let mut r = self.doc.rules.clone();
                let mut ch = false;
                let fields: [(&str, &str, f32); 8] = [("Clearance", "ru.cl", r.clearance), ("Default track", "ru.tw", r.track_width), ("Minimum track", "ru.mt", r.min_track), ("Via diameter", "ru.vd", r.via_dia), ("Via hole", "ru.vh", r.via_drill), ("Minimum hole", "ru.md", r.min_drill), ("Board edge gap", "ru.eg", r.edge_clearance), ("Hole to hole", "ru.hh", r.hole_to_hole)];
                let mut vals: Vec<f32> = fields.iter().map(|f| f.2).collect();
                for (i, (label, id, _)) in fields.iter().enumerate() {
                    let col = i % 2;
                    let row = i / 2;
                    let x = c.x + col as f32 * (c.w / 2.0);
                    let yy = y + row as f32 * 34.0;
                    self.ui.text(label, x, yy + 14.0, 12.5, t.text2);
                    ch |= self.ui.num_field(id, Rect::new(x + 130.0, yy, 90.0, 28.0), &mut vals[i], &mut self.numbuf);
                    self.ui.text("mm", x + 226.0, yy + 14.0, 11.5, t.text3);
                }
                if ch {
                    r.clearance = vals[0];
                    r.track_width = vals[1];
                    r.min_track = vals[2];
                    r.via_dia = vals[3];
                    r.via_drill = vals[4];
                    r.min_drill = vals[5];
                    r.edge_clearance = vals[6];
                    r.hole_to_hole = vals[7];
                }
                y += 4.0 * 34.0 + 16.0;
                self.ui.section(c.x, y, c.w, "Net classes — nets matching a pattern (use * at the end for 'starts with') get these rules");
                y += 18.0;
                let hdr = [("Name", 0.0), ("Nets", 0.2), ("Width", 0.5), ("Clearance", 0.6), ("Target length", 0.72), ("± tol.", 0.86)];
                for (n, f) in hdr {
                    self.ui.text_b(n, c.x + c.w * f, y + 8.0, 11.5, t.text3);
                }
                y += 20.0;
                let mut remove = None;
                for (i, cl) in r.classes.iter_mut().enumerate() {
                    let mut name = cl.name.clone();
                    let (c1, _) = self.ui.field(&format!("nc.n{}", i), Rect::new(c.x, y, c.w * 0.19, 28.0), &mut name, "");
                    let mut pats = cl.patterns.join(", ");
                    let (c2, _) = self.ui.field(&format!("nc.p{}", i), Rect::new(c.x + c.w * 0.2, y, c.w * 0.29, 28.0), &mut pats, "GND, +*");
                    if c1 {
                        cl.name = name;
                        ch = true;
                    }
                    if c2 {
                        cl.patterns = pats.split(',').map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()).collect();
                        ch = true;
                    }
                    ch |= self.ui.num_field(&format!("nc.w{}", i), Rect::new(c.x + c.w * 0.5, y, c.w * 0.09, 28.0), &mut cl.track_width, &mut self.numbuf);
                    ch |= self.ui.num_field(&format!("nc.c{}", i), Rect::new(c.x + c.w * 0.6, y, c.w * 0.1, 28.0), &mut cl.clearance, &mut self.numbuf);
                    ch |= self.ui.num_field(&format!("nc.l{}", i), Rect::new(c.x + c.w * 0.72, y, c.w * 0.12, 28.0), &mut cl.target_length, &mut self.numbuf);
                    ch |= self.ui.num_field(&format!("nc.t{}", i), Rect::new(c.x + c.w * 0.86, y, c.w * 0.08, 28.0), &mut cl.length_tolerance, &mut self.numbuf);
                    if self.ui.icon_button(Rect::new(c.x + c.w - 26.0, y + 2.0, 24.0, 24.0), Icon::Trash, false, "Remove class", "", "") {
                        remove = Some(i);
                    }
                    y += 34.0;
                }
                if let Some(i) = remove {
                    r.classes.remove(i);
                    ch = true;
                }
                if self.ui.ghost_button(Rect::new(c.x, y, 140.0, 26.0), "+ Add net class", t.accent) {
                    r.classes.push(NetClass { name: "New class".into(), patterns: vec![], track_width: r.track_width, clearance: r.clearance, target_length: 0.0, length_tolerance: 0.5 });
                    ch = true;
                }
                y += 40.0;
                self.ui.section(c.x, y, c.w, "Differential pairs");
                y += 16.0;
                let pairs_txt = r.diff_pairs.iter().map(|(a, b)| format!("{}/{}", a, b)).collect::<Vec<_>>().join(", ");
                let mut ptxt = self.numbuf.get("dp.txt").cloned().unwrap_or(pairs_txt);
                let (_, sub) = self.ui.field("dp.f", Rect::new(c.x, y, c.w - 140.0, 28.0), &mut ptxt, "USB_DP/USB_DN, ETH_TXP/ETH_TXN");
                self.numbuf.insert("dp.txt".into(), ptxt.clone());
                if sub {
                    r.diff_pairs = ptxt.split(',').filter_map(|s| {
                        let mut it = s.split('/');
                        Some((it.next()?.trim().to_uppercase(), it.next()?.trim().to_uppercase()))
                    }).filter(|(a, b)| !a.is_empty() && !b.is_empty()).collect();
                    self.numbuf.remove("dp.txt");
                    ch = true;
                }
                y += 34.0;
                let cu = self.d.cu();
                for (a, b) in &r.diff_pairs {
                    let la = cu.net_lengths.get(a).copied().unwrap_or(0.0);
                    let lb = cu.net_lengths.get(b).copied().unwrap_or(0.0);
                    let skew = (la - lb).abs();
                    self.ui.text(&format!("{} {:.2} mm · {} {:.2} mm · skew {:.2} mm", a, la, b, lb, skew), c.x, y + 10.0, 12.5, if skew > 0.5 { t.warn } else { t.text2 });
                    y += 20.0;
                }
                if ch {
                    self.edit("Edit design rules", |a| a.doc.rules = r.clone());
                }
                if !close {
                    self.modal = Some(Modal::Rules);
                }
                return;
            }
            Modal::Footprint { comp, mut q } => {
                let (c, close) = self.modal_frame("Choose a footprint", 560.0, 560.0);
                self.ui.field("fp.q", Rect::new(c.x, c.y, c.w, 32.0), &mut q, "Search footprints: 0805, SOIC, header…");
                let pins = self.doc.comp(comp).and_then(|cc| self.part(&cc.part)).map(|p| p.symbol.pins.iter().map(|x| x.num.clone()).collect::<Vec<_>>()).unwrap_or_default();
                let list = Rect::new(c.x, c.y + 44.0, c.w, c.h - 44.0);
                let fps: Vec<FootprintDef> = footprint_catalog().into_iter().filter(|f| f.name.to_lowercase().contains(&q.to_lowercase())).collect();
                let off = self.ui.scroll_area("fp", list, fps.len() as f32 * 40.0);
                self.ui.clip(list);
                let mut pick = None;
                for (i, f) in fps.iter().enumerate() {
                    let rr = Rect::new(list.x, list.y + i as f32 * 40.0 - off, list.w, 38.0);
                    if self.ui.hover(rr) {
                        self.ui.rrect(rr, 6.0, t.hover);
                    }
                    self.ui.text(&f.name, rr.x + 10.0, rr.y + 19.0, 13.5, t.text);
                    let ok = pins.iter().all(|p| f.pads.iter().any(|pd| &pd.num == p));
                    let msg = if ok { format!("{} pads · fits all {} pins", f.pads.len(), pins.len()) } else { format!("{} pads · does not match this part's pins", f.pads.len()) };
                    self.ui.text_r(&msg, rr.x + rr.w - 10.0, rr.y + 19.0, 11.5, if ok { t.ok } else { t.warn });
                    if self.ui.clicked(rr) {
                        pick = Some(f.name.clone());
                    }
                }
                self.ui.unclip();
                if let Some(n) = pick {
                    self.edit("Change footprint", |a| {
                        if let Some(cc) = a.doc.comp_mut(comp) {
                            cc.footprint = n.clone();
                        }
                    });
                    false
                } else {
                    if !close {
                        self.modal = Some(Modal::Footprint { comp, q });
                    }
                    return;
                }
            }
            Modal::PartCreator(mut d) => {
                let (c, close) = self.modal_frame("Create a custom part", 860.0, 620.0);
                let lw = 120.0;
                let fw = c.w * 0.5 - lw - 10.0;
                let mut y = c.y;
                for (label, id, which) in [("Name", "pc.n", 0), ("Designator prefix", "pc.p", 1), ("Value", "pc.v", 2), ("Pin names", "pc.pins", 3), ("Manufacturer", "pc.m", 4), ("Part number", "pc.mpn", 5), ("Description", "pc.d", 6)] {
                    self.ui.text(label, c.x, y + 14.0, 12.5, t.text2);
                    let s = match which {
                        0 => &mut d.name,
                        1 => &mut d.prefix,
                        2 => &mut d.value,
                        3 => &mut d.pins,
                        4 => &mut d.manufacturer,
                        5 => &mut d.mpn,
                        _ => &mut d.description,
                    };
                    self.ui.field(id, Rect::new(c.x + lw, y, fw, 28.0), s, "");
                    y += 36.0;
                }
                self.ui.para("Pin names separated by commas, in pin-number order. Names like VCC or GND are marked as power pins automatically.", c.x, y, c.w * 0.5 - 10.0, 11.5, t.text3);
                y += 40.0;
                let names: Vec<String> = d.pins.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                let n = names.len().max(1);
                let pkgs = ["Pin header", "DIP (through-hole)", "SOIC (surface)", "QFP (surface)"];
                self.ui.text("Package", c.x, y + 14.0, 12.5, t.text2);
                if let Some(i) = self.ui.segmented(Rect::new(c.x + lw, y, fw, 28.0), &["Header", "DIP", "SOIC", "QFP"], d.package) {
                    d.package = i;
                }
                y += 36.0;
                let even = (n + 1) / 2 * 2;
                let fp = match d.package {
                    0 => library::fp_header(n, 2.54),
                    1 => library::fp_dual_row(&format!("DIP-{}", even), even, 2.54, 3.81, pt(1.6, 1.6), 0.8, pt(3.2, even as f32 / 2.0 * 1.27 + 0.6)),
                    2 => library::fp_dual_row(&format!("SOIC-{}", even), even, 1.27, 2.7, pt(1.55, 0.6), 0.0, pt(1.95, even as f32 / 2.0 * 0.635 + 0.4)),
                    _ => {
                        let q4 = ((n + 3) / 4 * 4).max(8);
                        let row = q4 as f32 / 4.0 * 0.8 / 2.0 + 1.6;
                        library::fp_quad(&format!("QFP-{}", q4), q4, 0.8, row, pt(1.5, 0.5), row - 1.2)
                    }
                };
                self.ui.text(&format!("{} · {} pads", pkgs[d.package], fp.pads.len()), c.x + lw, y + 10.0, 12.0, t.text3);
                y += 26.0;
                let mut keep_lib = d.save_to_library;
                if self.ui.checkbox(Rect::new(c.x, y, 400.0, 24.0), "Also save to My Library for other projects", &mut keep_lib) {
                    d.save_to_library = keep_lib;
                }
                // Preview
                let sym = if names.is_empty() { library::auto_box_symbol(&["1".to_string()]) } else { library::auto_box_symbol(&names) };
                let part = PartDef {
                    id: format!("custom-{}", storage::safe_name(&d.name).to_lowercase().replace(' ', "-")),
                    name: d.name.clone(),
                    category: "My parts".into(),
                    description: if d.description.is_empty() { "Custom part".into() } else { d.description.clone() },
                    prefix: if d.prefix.trim().is_empty() { "U".into() } else { d.prefix.trim().to_uppercase() },
                    value: d.value.clone(),
                    package: fp.name.clone(),
                    mount: if d.package <= 1 { Mount::Tht } else { Mount::Smd },
                    manufacturer: d.manufacturer.clone(),
                    mpn: d.mpn.clone(),
                    supplier: String::new(),
                    supplier_pn: String::new(),
                    datasheet: String::new(),
                    price: 0.0,
                    stock: 0,
                    specs: vec![("Pins".into(), n.to_string())],
                    symbol: sym,
                    footprint: Some(fp),
                    model: Some(Model3d { kind: if d.package == 0 { BodyKind::Header } else { BodyKind::Block }, size: [4.0, (n as f32 / 2.0).max(1.0) * 1.6 + 1.0, if d.package == 0 { 8.5 } else { 1.6 }], color: [28, 28, 30] }),
                    power_port: false,
                    custom: true,
                };
                let pr = Rect::new(c.x + c.w * 0.5 + 10.0, c.y, c.w * 0.5 - 10.0, c.h - 50.0);
                self.part_preview(&part, Rect::new(pr.x, pr.y, pr.w, pr.h));
                let by = c.y + c.h - 34.0;
                let mut keep = !close;
                if self.ui.button("pc.ok", Rect::new(c.x + c.w - 180.0, by, 180.0, 34.0), "Create and place", true) && !names.is_empty() {
                    let mut part = part.clone();
                    let mut k = 2;
                    let base = part.id.clone();
                    while self.part(&part.id).is_some() {
                        part.id = format!("{}-{}", base, k);
                        k += 1;
                    }
                    let pid = part.id.clone();
                    let p2 = part.clone();
                    self.edit("Create custom part", |a| a.doc.custom_parts.push(p2));
                    if d.save_to_library {
                        self.user_parts.push(part);
                        storage::save_user_parts(&self.user_parts);
                    }
                    self.start_place(&pid);
                    self.toast("Part created — click in the schematic to place it.", t.ok);
                    keep = false;
                }
                if keep {
                    self.modal = Some(Modal::PartCreator(d));
                }
                return;
            }
            Modal::Console => {
                let (c, close) = self.modal_frame("Script console", 760.0, 520.0);
                let log_r = Rect::new(c.x, c.y, c.w, c.h - 44.0);
                self.ui.rrect(log_r, 6.0, t.canvas);
                let lines = self.console_log.clone();
                let off = self.ui.scroll_area("console", log_r, lines.len() as f32 * 18.0 + 16.0);
                self.ui.clip(log_r);
                let base = (lines.len() as f32 * 18.0 + 16.0 - log_r.h).max(0.0);
                for (i, l) in lines.iter().enumerate() {
                    let yy = log_r.y + 12.0 + i as f32 * 18.0 - base + (base - off).min(0.0).abs() * 0.0 - (off - base).min(0.0);
                    let col = if l.starts_with('>') { t.accent } else if l.starts_with('!') { t.error } else { t.text2 };
                    self.ui.text_mono(l, log_r.x + 10.0, yy, 12.5, col);
                }
                self.ui.unclip();
                let mut inp = self.console_in.clone();
                if self.ui.focus.is_none() {
                    self.ui.focus = Some("console.in".into());
                }
                let (_, sub) = self.ui.field("console.in", Rect::new(c.x, c.y + c.h - 34.0, c.w, 32.0), &mut inp, "e.g.  select R*   ·   set value 4.7k   ·   run pcb.drc   ·   help");
                if sub && !inp.trim().is_empty() {
                    self.console_log.push(format!("> {}", inp.trim()));
                    for line in inp.split(';') {
                        let out = self.exec_script(line.trim());
                        for o in out.lines() {
                            self.console_log.push(o.to_string());
                        }
                    }
                    inp.clear();
                    self.ui.focus = Some("console.in".into());
                }
                self.console_in = inp;
                if !close {
                    self.modal = Some(Modal::Console);
                } else {
                    self.ui.focus = None;
                }
                return;
            }
        };
        if keep {
            // handled above for stateful dialogs
        }
        let _ = keep;
    }

    // ------------------------------------------------------------ scripting

    /// A small automation language. Every command-palette command is available via `run`.
    pub fn exec_script(&mut self, line: &str) -> String {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            return String::new();
        }
        let arg = |i: usize| parts.get(i).copied().unwrap_or("");
        let rest = |i: usize| parts.iter().skip(i).copied().collect::<Vec<_>>().join(" ");
        match parts[0] {
            "help" => "Commands:\n  run <command-id>          run any command (see 'commands')\n  commands                  list command ids\n  select <pattern>          select parts by designator, * wildcard (R*, U1)\n  set value|mpn|footprint <text>   batch-edit selected parts\n  move <dx> <dy>            move selected parts (schematic units or mm on the board)\n  place <part-id> <x> <y>   place a library part on the current sheet\n  parts [query]             list library part ids\n  width <mm>                set width of selected tracks\n  net <name>                highlight a net\n  stats                     design summary".into(),
            "commands" => COMMANDS.iter().map(|c| format!("  {:<18} {}", c.id, c.title)).collect::<Vec<_>>().join("\n"),
            "run" => {
                if commands::find(arg(1)).is_some() {
                    self.run(arg(1));
                    format!("ran {}", arg(1))
                } else {
                    format!("! unknown command '{}' — type 'commands'", arg(1))
                }
            }
            "select" => {
                let pat = arg(1).to_uppercase();
                let m = |d: &str| if let Some(p) = pat.strip_suffix('*') { d.to_uppercase().starts_with(p) } else { d.eq_ignore_ascii_case(&pat) };
                self.sel = self.doc.components.iter().filter(|c| m(&c.designator)).map(|c| Sel::Comp(c.id)).collect();
                format!("selected {} part(s)", self.sel.len())
            }
            "set" => {
                let field = arg(1).to_lowercase();
                let val = rest(2);
                let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
                if ids.is_empty() {
                    return "! nothing selected — use 'select' first".into();
                }
                if !["value", "mpn", "footprint"].contains(&field.as_str()) {
                    return "! set value|mpn|footprint <text>".into();
                }
                self.edit("Script: set", |a| {
                    for id in &ids {
                        if let Some(c) = a.doc.comp_mut(*id) {
                            match field.as_str() {
                                "value" => c.value = val.clone(),
                                "mpn" => {
                                    c.fields.insert("MPN".into(), val.clone());
                                }
                                _ => c.footprint = val.clone(),
                            }
                        }
                    }
                });
                format!("set {} on {} part(s)", field, ids.len())
            }
            "move" => {
                let (dx, dy): (f32, f32) = (arg(1).parse().unwrap_or(0.0), arg(2).parse().unwrap_or(0.0));
                let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
                let pcb = self.view == View::Pcb;
                self.edit("Script: move", |a| {
                    for id in &ids {
                        if let Some(c) = a.doc.comp_mut(*id) {
                            if pcb {
                                if let Some(p) = c.pcb.as_mut() {
                                    p.pos = p.pos + pt(dx, dy);
                                }
                            } else {
                                c.pos = c.pos + pt(dx, dy);
                            }
                        }
                    }
                });
                format!("moved {} part(s)", ids.len())
            }
            "place" => {
                let (x, y): (f32, f32) = (arg(2).parse().unwrap_or(100.0), arg(3).parse().unwrap_or(100.0));
                let pid = arg(1).to_string();
                let sheet = self.sheet;
                let mut out = String::new();
                self.edit("Script: place", |a| match ops::add_component(&mut a.doc, &a.lib, &pid, sheet, pt(x, y).snap(10.0)) {
                    Some(id) => out = format!("placed {}", a.doc.comp(id).unwrap().designator),
                    None => out = format!("! no part '{}' — type 'parts'", pid),
                });
                out
            }
            "parts" => self.lib.parts.iter().filter(|p| part_matches(p, &rest(1))).map(|p| format!("  {:<16} {}", p.id, p.name)).collect::<Vec<_>>().join("\n"),
            "width" => {
                let w: f32 = arg(1).parse().unwrap_or(0.0);
                if w <= 0.0 {
                    return "! width <mm>".into();
                }
                let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Track(i) = s { Some(*i) } else { None }).collect();
                self.edit("Script: width", |a| {
                    for tr in a.doc.board.tracks.iter_mut() {
                        if ids.contains(&tr.id) {
                            tr.width = w;
                        }
                    }
                });
                format!("set width on {} track(s)", ids.len())
            }
            "net" => {
                self.highlight_net = Some(arg(1).to_uppercase());
                format!("highlighting {}", arg(1).to_uppercase())
            }
            "stats" => {
                let cu = self.d.cu();
                format!("{} parts, {} nets, {} tracks, {} vias, {}/{} nets routed, {} ERC and {} DRC findings", self.doc.components.iter().filter(|c| !c.designator.starts_with('#')).count(), self.d.net.nets.len(), self.doc.board.tracks.len(), self.doc.board.vias.len(), cu.routed_nets, cu.total_nets, self.d.erc.len(), self.d.drc.len())
            }
            other => format!("! unknown '{}' — type 'help'", other),
        }
    }
}
