//! Project dashboard.

use super::app::*;
use super::commands;
use super::icons::{self, Icon};
use super::kit::*;
use crate::engine::storage;
use crate::engine::templates;
use macroquad::prelude::*;

impl App {
    pub fn draw_home(&mut self) {
        let t = self.ui.t;
        let sw = screen_width();
        let sh = screen_height();
        // Top bar
        let top = Rect::new(0.0, 0.0, sw, 52.0);
        self.ui.rect(top, t.panel);
        self.ui.hline(0.0, sw, 51.5, t.line);
        self.ui.logo(vec2(27.0, 26.0), 30.0);
        self.ui.text_b("CADCraft", 50.0, 26.0, 17.0, t.text);
        self.ui.text("schematic & PCB studio", 50.0 + self.ui.text_wb("CADCraft", 17.0) + 10.0, 27.0, 12.5, t.text3);
        let b = Rect::new(sw - 44.0, 10.0, 32.0, 32.0);
        if self.ui.icon_button(b, Icon::Settings, false, "Settings", "", "") {
            self.run("app.settings");
        }
        let b = Rect::new(sw - 80.0, 10.0, 32.0, 32.0);
        if self.ui.icon_button(b, if self.s.dark { Icon::Sun } else { Icon::Moon }, false, "Light / dark theme", "", "") {
            self.run("view.theme");
        }
        let mr = Rect::new(sw - 260.0, 11.0, 168.0, 30.0);
        if let Some(i) = self.ui.segmented(mr, &["Beginner", "Pro"], self.s.pro as usize) {
            if (i == 1) != self.s.pro {
                self.run("view.mode");
            }
        }
        // Nav
        let nav = Rect::new(0.0, 52.0, 230.0, sh - 52.0);
        self.ui.rect(nav, t.panel);
        self.ui.vline(nav.x + nav.w - 0.5, nav.y, nav.y + nav.h, t.line);
        let mut y = nav.y + 16.0;
        for (i, (label, icon)) in [("Projects", Icon::Folder), ("Templates & examples", Icon::Sheet), ("Learn", Icon::Help)].iter().enumerate() {
            let rr = Rect::new(12.0, y, nav.w - 24.0, 34.0);
            let on = self.home_tab == i;
            if on {
                self.ui.rrect(rr, 6.0, t.raised);
            } else if self.ui.hover(rr) {
                self.ui.rrect(rr, 6.0, t.hover);
            }
            icons::draw(*icon, vec2(rr.x + 18.0, rr.y + 17.0), 7.0, if on { t.accent } else { t.text3 });
            self.ui.text(label, rr.x + 34.0, rr.y + 17.0, 13.5, if on { t.text } else { t.text2 });
            if self.ui.clicked(rr) {
                self.home_tab = i;
            }
            y += 38.0;
        }
        let pb = Rect::new(12.0, nav.y + nav.h - 54.0, nav.w - 24.0, 38.0);
        if self.ui.button("home.tut", pb, "Start the tutorial", false) {
            self.run("help.tutorial");
        }
        // Main
        let main = Rect::new(nav.w, 52.0, sw - nav.w, sh - 52.0);
        let cw = main.w.min(980.0) - 64.0;
        let x = main.x + (main.w - cw) / 2.0;
        let mut y = main.y + 36.0;
        match self.home_tab {
            0 => {
                self.ui.text_b("Projects", x, y, 24.0, t.text);
                let nb = Rect::new(x + cw - 150.0, y - 18.0, 150.0, 36.0);
                self.ui.anchor("home.new", nb);
                if self.ui.button("home.new", nb, "New project", true) {
                    self.run("file.new");
                }
                let ir = Rect::new(x + cw - 330.0, y - 18.0, 170.0, 36.0);
                if self.ui.button("home.imp", ir, "Import KiCad / file…", false) {
                    self.run("file.import");
                }
                if self.ui.hover(ir) {
                    self.ui.tooltip("home.imp", "Import a project", "Bring in a whole KiCad project (schematic sheets and board) or a CADCraft project file. You can also drop the file onto the window.", "Ctrl+O");
                }
                y += 30.0;
                self.ui.text(&format!("Stored on this computer in {}", storage::projects_dir().display()), x, y, 12.0, t.text3);
                y += 26.0;
                if self.home_list.is_empty() {
                    let er = Rect::new(x, y, cw, 150.0);
                    self.ui.rrect(er, 10.0, t.panel);
                    self.ui.rrect_line(er, 10.0, 1.0, t.line);
                    self.ui.text_b("No projects yet", x + 24.0, y + 34.0, 16.0, t.text);
                    self.ui.para("Start from a template — the LED starter walks you through your first board in about ten minutes — or create a blank project.", x + 24.0, y + 52.0, cw - 48.0, 13.0, t.text2);
                    if self.ui.button("home.led", Rect::new(x + 24.0, y + 100.0, 190.0, 34.0), "Open the LED starter", true) {
                        self.new_from_template("led", "LED starter");
                    }
                    if self.ui.button("home.555", Rect::new(x + 224.0, y + 100.0, 190.0, 34.0), "Open the 555 example", false) {
                        self.new_from_template("555", "555 blinker");
                    }
                    y += 170.0;
                } else {
                    let list = self.home_list.iter().map(|p| (p.name.clone(), p.path.clone(), p.modified, p.has_recovery)).collect::<Vec<_>>();
                    self.ui.rect(Rect::new(x, y, cw, 30.0), t.panel2);
                    self.ui.text_b("Name", x + 14.0, y + 15.0, 12.0, t.text2);
                    self.ui.text_b("Last changed", x + cw * 0.6, y + 15.0, 12.0, t.text2);
                    y += 32.0;
                    for (name, path, modified, rec) in list.into_iter().take(14) {
                        let rr = Rect::new(x, y, cw, 40.0);
                        if self.ui.hover(rr) {
                            self.ui.rrect(rr, 6.0, t.hover);
                        }
                        icons::draw(Icon::Board, vec2(x + 20.0, y + 20.0), 8.0, t.accent);
                        self.ui.text(&name, x + 40.0, y + 20.0, 14.0, t.text);
                        let age = crate::engine::model::now_secs().saturating_sub(modified);
                        let when = if age < 3600 { format!("{} min ago", age / 60) } else if age < 86400 { format!("{} hours ago", age / 3600) } else { format!("{} days ago", age / 86400) };
                        self.ui.text(&when, x + cw * 0.6, y + 20.0, 12.5, t.text3);
                        if rec {
                            self.ui.badge(x + 44.0 + self.ui.text_w(&name, 14.0) + 6.0, y + 20.0, "unsaved work recovered", t.warn);
                        }
                        if self.ui.clicked(rr) {
                            if rec {
                                self.modal = Some(Modal::Recovery { path: path.clone() });
                            } else {
                                self.open_path(path.clone());
                            }
                        }
                        self.ui.hline(x, x + cw, y + 40.5, t.line);
                        y += 41.0;
                    }
                }
                y += 24.0;
                self.ui.text_b("Start from a template", x, y, 15.0, t.text);
                y += 22.0;
                self.template_rows(x, y, cw);
            }
            1 => {
                self.ui.text_b("Templates & examples", x, y, 24.0, t.text);
                y += 36.0;
                self.template_rows(x, y, cw);
            }
            _ => {
                self.ui.text_b("Learn", x, y, 24.0, t.text);
                y += 36.0;
                let er = Rect::new(x, y, cw, 110.0);
                self.ui.rrect(er, 10.0, t.panel);
                self.ui.rrect_line(er, 10.0, 1.0, t.line);
                self.ui.text_b("Your first PCB, step by step", x + 20.0, y + 28.0, 15.0, t.text);
                self.ui.para("A guided walkthrough: read a schematic, change a part, run the checks, draw copper tracks, see it in 3D and export factory files.", x + 20.0, y + 44.0, cw - 240.0, 12.5, t.text2);
                if self.ui.button("learn.tut", Rect::new(x + cw - 190.0, y + 36.0, 170.0, 36.0), "Start tutorial", true) {
                    self.run("help.tutorial");
                }
                y += 130.0;
                self.ui.text_b("Words you will meet", x, y, 15.0, t.text);
                y += 20.0;
                let colw = (cw - 24.0) / 2.0;
                let mut cy = [y, y];
                for (i, (k, d)) in commands::GLOSSARY.iter().enumerate() {
                    let col = i % 2;
                    let xx = x + col as f32 * (colw + 24.0);
                    self.ui.text_b(k, xx, cy[col] + 8.0, 13.0, t.text);
                    let h = self.ui.para(d, xx, cy[col] + 16.0, colw, 12.0, t.text2);
                    cy[col] += h + 26.0;
                }
            }
        }
    }

    fn template_rows(&mut self, x: f32, mut y: f32, cw: f32) {
        let t = self.ui.t;
        for tp in templates::templates() {
            let rr = Rect::new(x, y, cw, 56.0);
            let h = self.ui.hover(rr);
            if h {
                self.ui.rrect(rr, 6.0, t.hover);
            }
            self.ui.text_b(tp.name, x + 14.0, y + 18.0, 14.0, t.text);
            let lw = self.ui.text_wb(tp.name, 14.0);
            let c = match tp.level {
                "Beginner" => t.ok,
                "Intermediate" => t.tip,
                _ => t.text3,
            };
            self.ui.badge(x + 24.0 + lw, y + 18.0, tp.level, c);
            self.ui.text(tp.blurb, x + 14.0, y + 38.0, 12.5, t.text2);
            if self.ui.ghost_button(Rect::new(x + cw - 120.0, y + 14.0, 110.0, 28.0), "Use template", t.accent) {
                self.new_from_template(tp.id, tp.name);
            } else if self.ui.clicked(rr) {
                self.modal = Some(Modal::NewProject { name: tp.name.to_string(), template: templates::templates().iter().position(|x| x.id == tp.id).unwrap_or(0), w: 50.0, h: 40.0, layers: 2, pro: self.s.pro });
            }
            self.ui.hline(x, x + cw, y + 56.5, t.line);
            y += 57.0;
        }
    }
}
