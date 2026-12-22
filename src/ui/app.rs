//! Application state, frame loop, commands, top bar, docks and status bar.

use super::commands::{self, COMMANDS};
use super::icons::Icon;
use super::kit::*;
use crate::engine::checks::{self, Fix, Issue, ReadyItem, Severity, Where};
use crate::engine::geom::*;
use crate::engine::library::*;
use crate::engine::model::*;
use crate::engine::netlist::{self, Copper, NetInfo};
use crate::engine::ops::{self, History};
use crate::engine::storage::{self, ProjectEntry, Settings};
use crate::engine::templates;
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Screen {
    Home,
    Editor,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum View {
    Sch,
    Pcb,
    D3,
    Mfg,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Wire,
    Label,
    NoConnect,
    Text,
    Place,
    Track,
    Via,
    Pour,
    Outline,
    Measure,
}

impl Tool {
    pub fn hint(self, pro: bool) -> &'static str {
        match self {
            Tool::Select => {
                if pro {
                    "Click to select · drag to move · drag empty space to box-select · Shift adds · middle-drag or Space pans"
                } else {
                    "Click a part to see its details. Drag to move it. Scroll to zoom, drag with the middle button to pan."
                }
            }
            Tool::Wire => "Click a pin to start a wire, click to bend it, and click another pin to finish. Space swaps the bend. Esc stops.",
            Tool::Label => "Click on a wire end or pin to name that connection. The name is set in the bar above the canvas.",
            Tool::NoConnect => "Click on a pin you intentionally leave unused. The checker will stop warning about it.",
            Tool::Text => "Click to place a note on the sheet.",
            Tool::Place => "Click to drop the part. R rotates it. Hold Shift to keep placing copies. Esc cancels.",
            Tool::Track => "Click a pad to start a track, click to add corners (45° angles), click the destination pad to finish. V adds a via and changes layer. Backspace removes the last segment.",
            Tool::Via => "Click to place a via. It takes the net of the copper you click on.",
            Tool::Pour => "Drag a rectangle to fill with copper. It connects to the net set in the bar above (usually GND).",
            Tool::Outline => "Drag a rectangle to set the board shape. In Select mode you can drag the outline corners.",
            Tool::Measure => "Drag to measure. Shows distance and horizontal/vertical offsets.",
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct Cam {
    pub center: Pt,
    pub zoom: f32,
}

#[derive(Clone)]
pub struct Route {
    pub pts: Vec<Pt>,
    pub layer: Layer,
    pub net: String,
    pub width: f32,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
}

#[derive(Clone)]
pub enum Drag {
    Pan { mouse: Vec2, center: Pt },
    Move { start: Pt, orig: Vec<(Sel, Pt)>, ends: Vec<(Id, bool, Pt)>, moved: bool, before: String },
    MoveItems { start: Pt, before: String, tracks: Vec<(Id, Pt, Pt)>, vias: Vec<(Id, Pt)>, moved: bool },
    Box { start: Pt },
    Vertex { idx: usize, before: String },
    Rect { start: Pt },
}

pub enum Modal {
    NewProject { name: String, template: usize, w: f32, h: f32, layers: u8, pro: bool },
    Recovery { path: PathBuf },
    Stackup,
    Rules,
    Settings { rebinding: Option<String> },
    Glossary { q: String },
    Diff { title: String, lines: Vec<String> },
    PartCreator(PartDraft),
    Console,
    Import { path: String, found: Vec<PathBuf> },
    Report { title: String, lines: Vec<String> },
    Welcome,
    Footprint { comp: Id, q: String },
}

#[derive(Clone)]
pub struct PartDraft {
    pub name: String,
    pub prefix: String,
    pub value: String,
    pub pins: String,
    pub package: usize,
    pub mpn: String,
    pub manufacturer: String,
    pub description: String,
    pub save_to_library: bool,
}

pub struct D3 {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub explode: f32,
    pub parts: bool,
    pub top: bool,
    pub bottom: bool,
    pub silk: bool,
    pub mask: usize,
    pub drag: Option<(Vec2, f32, f32)>,
    pub hover: Option<Id>,
    pub pan: Vec3,
    pub pan_drag: Option<(Vec2, Vec3)>,
    /// Background: 0 light grey, 1 dark.
    pub bg: u8,
    pub ortho: bool,
    pub silk_white: bool,
    /// Pad finish: 0 ENIG (gold), 1 HASL (silver).
    pub finish: u8,
    pub copper: bool,
    /// Show parts marked "do not populate" (as pale bodies).
    pub dnp: bool,
    pub export_size: usize,
    pub transparent: bool,
    pub scene: Option<Box<super::view3d::Scene3d>>,
    pub gfx: Option<Box<super::view3d::Gfx3d>>,
}

#[derive(Default)]
pub struct Derived {
    pub net: NetInfo,
    pub cu: Option<Copper>,
    pub erc: Vec<Issue>,
    pub drc: Vec<Issue>,
    pub tips: Vec<Issue>,
    pub ready: Vec<ReadyItem>,
}

impl Derived {
    pub fn cu(&self) -> &Copper {
        self.cu.as_ref().unwrap()
    }
}

pub struct Toast {
    pub text: String,
    pub until: f64,
    pub color: Color,
}

pub struct App {
    pub ui: Ui,
    pub s: Settings,
    pub lib: Library,
    pub user_parts: Vec<PartDef>,
    /// Started by a check (--screenshot / --self-test): never write to the person's projects.
    pub automated: bool,
    pub screen: Screen,
    pub view: View,
    pub doc: Document,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub hist: History,
    pub rev: u64,
    pub d: Derived,
    d_rev: u64,
    d_time: f64,
    pub sel: Vec<Sel>,
    pub sheet: Id,
    pub sch_cam: Cam,
    pub pcb_cam: Cam,
    pub tool: Tool,
    pub placing: Option<String>,
    pub ghost_rot: u8,
    pub wire: Option<Vec<Pt>>,
    pub wire_hfirst: bool,
    pub route: Option<Route>,
    pub measure: Option<(Pt, Pt)>,
    pub drag: Option<Drag>,
    pub active_layer: Layer,
    pub hidden: HashSet<Layer>,
    pub show_ratsnest: bool,
    pub highlight_net: Option<String>,
    pub label_name: String,
    pub note_text: String,
    pub pour_net: String,
    pub numbuf: HashMap<String, String>,
    pub modal: Option<Modal>,
    pub palette: Option<(String, usize)>,
    pub toasts: Vec<Toast>,
    pub tutorial: Option<(usize, bool)>,
    pub lib_q: String,
    pub lib_cat: usize,
    pub lib_mount: usize,
    pub lib_pick: Option<String>,
    pub lib_drag: Option<String>,
    pub issue_filter: usize,
    pub issue_open: Option<String>,
    pub flash: Option<(Pt, f64)>,
    pub project_q: String,
    pub version_label: String,
    pub d3: D3,
    pub mfg_hidden: HashSet<Layer>,
    pub mfg_tab: usize,
    pub export_result: Option<(PathBuf, Vec<(String, usize)>)>,
    pub last_autosave: f64,
    pub home_list: Vec<ProjectEntry>,
    pub home_tab: usize,
    pub console_log: Vec<String>,
    pub console_in: String,
    pub canvas: Rect,
    pub ctx_rect: Rect,
    pub left_tab: String,
    pub right_tab: String,
    pub resizing: Option<bool>,
    pub cursor: Pt,
    pub space_pan: bool,
    pub frame: u64,
    pub status_msg: String,
    pub selftest_note: Vec<String>,
    pub ran: HashSet<String>,
    pub tut_start_unrouted: usize,
    pub tut_done_at: Option<f64>,
}

impl App {
    pub fn new(fonts: Fonts, screenshot: bool) -> App {
        let s = if screenshot { Settings { onboarded: true, ..Settings::default() } } else { Settings::load() };
        let t = if s.dark { Theme::dark() } else { Theme::light() };
        let lib = Library::new();
        let doc = Document::new("Untitled", 50.0, 40.0, 2);
        let sheet = doc.sheets[0].id;
        let mut app = App {
            ui: Ui::new(t, fonts),
            s,
            lib,
            user_parts: if screenshot { vec![] } else { storage::load_user_parts() },
            automated: screenshot,
            screen: Screen::Home,
            view: View::Sch,
            doc,
            path: None,
            dirty: false,
            hist: History::new(),
            rev: 1,
            d: Derived::default(),
            d_rev: 0,
            d_time: 0.0,
            sel: vec![],
            sheet,
            sch_cam: Cam { center: pt(400.0, 300.0), zoom: 1.4 },
            pcb_cam: Cam { center: pt(25.0, 20.0), zoom: 12.0 },
            tool: Tool::Select,
            placing: None,
            ghost_rot: 0,
            wire: None,
            wire_hfirst: true,
            route: None,
            measure: None,
            drag: None,
            active_layer: Layer::TopCu,
            hidden: HashSet::new(),
            show_ratsnest: true,
            highlight_net: None,
            label_name: "SIGNAL".into(),
            note_text: "Note".into(),
            pour_net: "GND".into(),
            numbuf: HashMap::new(),
            modal: None,
            palette: None,
            toasts: vec![],
            tutorial: None,
            lib_q: String::new(),
            lib_cat: 0,
            lib_mount: 0,
            lib_pick: None,
            lib_drag: None,
            issue_filter: 0,
            issue_open: None,
            flash: None,
            project_q: String::new(),
            version_label: String::new(),
            d3: D3 {
                yaw: 0.42,
                pitch: 0.62,
                dist: 70.0,
                explode: 0.0,
                parts: true,
                top: true,
                bottom: true,
                silk: true,
                mask: 0,
                drag: None,
                hover: None,
                pan: Vec3::ZERO,
                pan_drag: None,
                bg: 0,
                ortho: false,
                silk_white: true,
                finish: 0,
                copper: true,
                dnp: false,
                export_size: 0,
                transparent: false,
                scene: None,
                gfx: None,
            },
            mfg_hidden: HashSet::new(),
            mfg_tab: 0,
            export_result: None,
            last_autosave: 0.0,
            home_list: if screenshot { vec![] } else { storage::list_projects() },
            home_tab: 0,
            console_log: vec!["Type 'help' to list script commands.".into()],
            console_in: String::new(),
            canvas: Rect::new(0.0, 0.0, 100.0, 100.0),
            ctx_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            left_tab: "library".into(),
            right_tab: "inspector".into(),
            resizing: None,
            cursor: pt(0.0, 0.0),
            space_pan: false,
            frame: 0,
            status_msg: String::new(),
            selftest_note: vec![],
            ran: HashSet::new(),
            tut_start_unrouted: 0,
            tut_done_at: None,
        };
        app.refresh(true);
        if !app.s.onboarded && !screenshot {
            app.modal = Some(Modal::Welcome);
        }
        app
    }

    // ------------------------------------------------------------ document plumbing

    pub fn part(&self, id: &str) -> Option<&PartDef> {
        self.lib.get(&self.doc.custom_parts, id).or_else(|| self.user_parts.iter().find(|p| p.id == id))
    }

    pub fn snapshot(&self) -> String {
        self.doc.to_json_lean()
    }

    /// Record an undo step. Call with the snapshot taken before the change.
    pub fn commit(&mut self, label: &str, before: String) {
        self.hist.push(label, before);
        self.touch();
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.rev += 1;
    }

    /// Run a closure as one undoable edit.
    pub fn edit<F: FnOnce(&mut App)>(&mut self, label: &str, f: F) {
        let before = self.snapshot();
        f(self);
        if self.snapshot() != before {
            self.commit(label, before);
        }
    }

    fn restore(&mut self, s: &str) {
        if let Ok(mut d) = serde_json::from_str::<Document>(s) {
            d.versions = std::mem::take(&mut self.doc.versions);
            self.doc = d;
            if self.doc.sheet(self.sheet).is_none() {
                self.sheet = self.doc.sheets[0].id;
            }
            self.sel.retain(|_| true);
            self.touch();
        }
    }

    pub fn undo(&mut self) {
        let cur = self.snapshot();
        if let Some((l, s)) = self.hist.undo(cur) {
            self.restore(&s);
            self.toast(&format!("Undid: {}", l), self.ui.t.text2);
        } else {
            self.toast("Nothing to undo", self.ui.t.text3);
        }
    }

    pub fn redo(&mut self) {
        let cur = self.snapshot();
        if let Some((l, s)) = self.hist.redo(cur) {
            self.restore(&s);
            self.toast(&format!("Redid: {}", l), self.ui.t.text2);
        }
    }

    /// Recompute nets, copper connectivity and checks when the document changed.
    pub fn refresh(&mut self, force: bool) {
        if self.d_rev == self.rev && !force {
            return;
        }
        let now = get_time();
        let dragging = matches!(self.drag, Some(Drag::Move { .. }) | Some(Drag::MoveItems { .. }));
        if dragging && now - self.d_time < 0.08 && !force {
            return;
        }
        self.d_time = now;
        self.d_rev = self.rev;
        // Parts from the personal library become part of the project once used.
        let missing: Vec<PartDef> = self
            .doc
            .components
            .iter()
            .filter(|c| self.lib.get(&self.doc.custom_parts, &c.part).is_none())
            .filter_map(|c| self.user_parts.iter().find(|p| p.id == c.part).cloned())
            .collect();
        for p in missing {
            if !self.doc.custom_parts.iter().any(|q| q.id == p.id) {
                self.doc.custom_parts.push(p);
            }
        }
        let net = netlist::extract(&self.doc, &self.lib);
        let cu = netlist::copper(&self.doc, &self.lib, &net);
        let (erc, drc, tips) = if self.s.live_checks || force {
            (checks::erc(&self.doc, &self.lib, &net), checks::drc(&self.doc, &self.lib, &net, &cu), checks::placement_tips(&self.doc, &self.lib, &net, &cu))
        } else {
            (std::mem::take(&mut self.d.erc), std::mem::take(&mut self.d.drc), std::mem::take(&mut self.d.tips))
        };
        let ready = checks::readiness(&self.doc, &self.lib, &erc, &drc, &cu);
        self.d = Derived { net, cu: Some(cu), erc, drc, tips, ready };
    }

    pub fn toast(&mut self, s: &str, c: Color) {
        self.toasts.push(Toast { text: s.to_string(), until: get_time() + 3.0, color: c });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn issues(&self) -> Vec<&Issue> {
        let mut v: Vec<&Issue> = vec![];
        let f = self.issue_filter;
        if f == 0 || f == 1 {
            v.extend(self.d.erc.iter());
        }
        if f == 0 || f == 2 {
            v.extend(self.d.drc.iter());
            v.extend(self.d.tips.iter());
        }
        v.sort_by_key(|i| i.sev);
        v
    }

    pub fn counts(&self) -> (usize, usize) {
        let all = self.d.erc.iter().chain(self.d.drc.iter());
        let mut e = 0;
        let mut w = 0;
        for i in all {
            match i.sev {
                Severity::Error => e += 1,
                Severity::Warning => w += 1,
                _ => {}
            }
        }
        (e, w)
    }

    // ------------------------------------------------------------ projects

    pub fn open_doc(&mut self, doc: Document, path: Option<PathBuf>) {
        self.doc = doc;
        self.path = path;
        self.dirty = false;
        self.hist.clear();
        self.sel.clear();
        self.sheet = self.doc.sheets[0].id;
        self.screen = Screen::Editor;
        self.view = View::Sch;
        self.tool = Tool::Select;
        self.route = None;
        self.wire = None;
        self.highlight_net = None;
        self.export_result = None;
        self.touch();
        self.dirty = false;
        self.refresh(true);
        self.fit_sch();
        self.fit_pcb();
        self.last_autosave = get_time();
    }

    /// A project file path for `name` that does not overwrite an existing project.
    fn unique_project_path(name: &str) -> PathBuf {
        let path = storage::project_path(name);
        if !path.exists() {
            return path;
        }
        let mut i = 2;
        loop {
            let p = storage::project_path(&format!("{} {}", name, i));
            if !p.exists() {
                return p;
            }
            i += 1;
        }
    }

    pub fn new_from_template(&mut self, tid: &str, name: &str) {
        let doc = templates::build(tid, name, &self.lib);
        let path = Self::unique_project_path(name);
        self.open_doc(doc, Some(path));
        self.dirty = true;
    }

    /// Keeps unsaved work in the open project before another project replaces it.
    fn save_before_switch(&mut self) {
        if self.screen == Screen::Editor && self.dirty && !self.automated {
            self.save();
        }
    }

    /// Imports a CADCraft project file, or a KiCad project (a .kicad_pro, .kicad_sch or
    /// .kicad_pcb file, or the folder holding them), and opens it as a new CADCraft project.
    /// The KiCad files are only read; the result is saved as a separate CADCraft project.
    pub fn import_path(&mut self, p: &std::path::Path) -> Result<(), String> {
        let low = p.to_string_lossy().to_lowercase();
        if low.ends_with(".json") {
            let d = storage::load(p).map_err(|e| format!("{} — check the path and that the file ends in .cadcraft.json", e))?;
            self.save_before_switch();
            let dest = Self::unique_project_path(&d.name);
            let _ = storage::save(&d, &dest);
            self.open_doc(d, Some(dest));
            self.toast("Project imported", self.ui.t.ok);
            return Ok(());
        }
        let is_kicad = p.is_dir() || low.ends_with(".kicad_pro") || low.ends_with(".kicad_sch") || low.ends_with(".kicad_pcb");
        if !is_kicad {
            return Err("That file type isn't supported. Pick a .cadcraft.json file, a KiCad project (.kicad_pro, .kicad_sch, .kicad_pcb) or the folder that holds it.".into());
        }
        let (doc, rep) = crate::engine::kicad::import(p, &self.lib)?;
        self.save_before_switch();
        let path = Self::unique_project_path(&doc.name);
        if self.automated {
            self.open_doc(doc, None);
        } else {
            self.open_doc(doc, Some(path.clone()));
            let _ = storage::save(&self.doc, &path);
            self.home_list = storage::list_projects();
        }
        self.dirty = false;
        let saved = if self.automated { "Not saved (automated check).".to_string() } else { format!("Saved as a new CADCraft project: {}", path.display()) };
        let mut lines = vec![format!("Imported '{}': {}.", rep.project, rep.summary()), saved, String::new()];
        if rep.notes.is_empty() {
            lines.push("Everything in the KiCad project was carried over.".into());
        } else {
            lines.push("What to know about this import:".into());
            lines.extend(rep.notes.iter().map(|n| format!("• {}", n)));
        }
        lines.push(String::new());
        lines.push("Your KiCad files were not changed. Run the checks (Issues panel) to see anything that needs attention.".into());
        self.modal = Some(Modal::Report { title: "KiCad project imported".into(), lines });
        self.toast("KiCad project imported", self.ui.t.ok);
        Ok(())
    }

    pub fn save(&mut self) {
        let path = self.path.clone().unwrap_or_else(|| storage::project_path(&self.doc.name));
        match storage::save(&self.doc, &path) {
            Ok(()) => {
                let _ = std::fs::remove_file(storage::autosave_path(&path));
                self.path = Some(path);
                self.dirty = false;
                self.toast("Saved", self.ui.t.ok);
            }
            Err(e) => self.toast(&format!("Save failed: {} — check the folder is writable.", e), self.ui.t.error),
        }
    }

    fn autosave(&mut self) {
        let iv = self.s.autosave_secs.max(5) as f64;
        if self.screen != Screen::Editor || !self.dirty || get_time() - self.last_autosave < iv {
            return;
        }
        self.last_autosave = get_time();
        if let Some(p) = &self.path {
            let a = storage::autosave_path(p);
            if storage::save(&self.doc, &a).is_ok() {
                self.status_msg = "Autosaved".into();
            }
        }
    }

    pub fn open_path(&mut self, p: PathBuf) {
        match storage::load(&p) {
            Ok(d) => {
                self.open_doc(d, Some(p));
            }
            Err(e) => self.toast(&e, self.ui.t.error),
        }
    }

    pub fn save_version(&mut self) {
        let label = if self.version_label.trim().is_empty() { format!("Version {}", self.doc.versions.len() + 1) } else { self.version_label.trim().to_string() };
        let snap = self.snapshot();
        self.doc.versions.push(Version { time: now_secs(), label: label.clone(), doc: snap });
        self.version_label.clear();
        self.dirty = true;
        self.toast(&format!("Saved version '{}'", label), self.ui.t.ok);
    }

    // ------------------------------------------------------------ cameras

    pub fn sch_bounds(&self) -> Bx {
        let mut b = Bx::empty();
        for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet) {
            b.add_pt(c.pos - pt(50.0, 50.0));
            b.add_pt(c.pos + pt(50.0, 50.0));
        }
        if let Some(sh) = self.doc.sheet(self.sheet) {
            for w in &sh.wires {
                b.add_pt(w.a);
                b.add_pt(w.b);
            }
            for l in &sh.labels {
                b.add_pt(l.pos);
            }
        }
        if b.is_empty() {
            b = Bx::new(pt(0.0, 0.0), pt(800.0, 560.0));
        }
        b
    }

    pub fn fit_sch(&mut self) {
        let b = self.sch_bounds().grow(40.0);
        let c = self.canvas_guess();
        self.sch_cam = Cam { center: b.center(), zoom: (c.w / b.w()).min(c.h / b.h()).clamp(0.3, 4.0) };
    }

    pub fn fit_pcb(&mut self) {
        let mut b = self.doc.board.outline_box();
        for c in &self.doc.components {
            if let Some(p) = &c.pcb {
                b.add_pt(p.pos);
            }
        }
        if b.is_empty() {
            b = Bx::new(pt(0.0, 0.0), pt(50.0, 40.0));
        }
        let b = b.grow(5.0);
        let c = self.canvas_guess();
        self.pcb_cam = Cam { center: b.center(), zoom: (c.w / b.w()).min(c.h / b.h()).clamp(1.0, 200.0) };
    }

    fn canvas_guess(&self) -> Rect {
        let (l, r) = self.dock_widths();
        Rect::new(46.0 + l, 84.0, (screen_width() - 46.0 - l - r).max(200.0), (screen_height() - 84.0 - 26.0 - 40.0).max(200.0))
    }

    pub fn dock_widths(&self) -> (f32, f32) {
        let l = if self.s.left_open { self.s.left_w } else { 0.0 };
        let r = if self.s.right_open { self.s.right_w } else { 0.0 };
        (l, r)
    }

    pub fn cam(&self) -> Cam {
        if self.view == View::Pcb {
            self.pcb_cam
        } else {
            self.sch_cam
        }
    }
    pub fn w2s(&self, p: Pt) -> Vec2 {
        let c = self.cam();
        let r = self.canvas;
        vec2(r.x + r.w / 2.0 + (p.x - c.center.x) * c.zoom, r.y + r.h / 2.0 + (p.y - c.center.y) * c.zoom)
    }
    pub fn s2w(&self, v: Vec2) -> Pt {
        let c = self.cam();
        let r = self.canvas;
        pt((v.x - r.x - r.w / 2.0) / c.zoom + c.center.x, (v.y - r.y - r.h / 2.0) / c.zoom + c.center.y)
    }
    pub fn zoom_at(&mut self, factor: f32, at: Vec2) {
        let before = self.s2w(at);
        let pcb = self.view == View::Pcb;
        {
            let c = if pcb { &mut self.pcb_cam } else { &mut self.sch_cam };
            c.zoom = (c.zoom * factor).clamp(if pcb { 0.5 } else { 0.15 }, if pcb { 400.0 } else { 12.0 });
        }
        let after = self.s2w(at);
        let c = if pcb { &mut self.pcb_cam } else { &mut self.sch_cam };
        c.center = c.center + (before - after);
    }

    pub fn goto(&mut self, at: Where, p: Pt) {
        match at {
            Where::Sheet(s) => {
                self.view = View::Sch;
                self.sheet = s;
                self.sch_cam.center = p;
                self.sch_cam.zoom = self.sch_cam.zoom.max(1.6);
            }
            Where::Board => {
                self.view = View::Pcb;
                self.pcb_cam.center = p;
                self.pcb_cam.zoom = self.pcb_cam.zoom.max(14.0);
            }
            Where::None => {}
        }
        self.flash = Some((p, get_time()));
    }

    /// Cross-probe: show the selected component in the other editor.
    pub fn cross_probe(&mut self, id: Id) {
        let Some(c) = self.doc.comp(id) else { return };
        if self.view == View::Pcb {
            let (s, p) = (c.sheet, c.pos);
            self.goto(Where::Sheet(s), p);
        } else if let Some(pl) = &c.pcb {
            let p = pl.pos;
            self.goto(Where::Board, p);
        } else {
            self.toast("This part is not on the board yet — use 'Update board from schematic'.", self.ui.t.warn);
        }
        self.sel = vec![Sel::Comp(id)];
    }

    pub fn apply_fix(&mut self, f: Fix) {
        match f {
            Fix::NoConnect(sheet, p) => self.edit("Mark pin unused", |a| {
                let id = a.doc.new_id();
                if let Some(s) = a.doc.sheet_mut(sheet) {
                    s.noconnects.push(NoConnect { id, pos: p });
                }
            }),
            Fix::Annotate => self.run("sch.annotate"),
            Fix::MoveNear(id, p) => self.edit("Move part closer", |a| {
                if let Some(pl) = a.doc.comp_mut(id).and_then(|c| c.pcb.as_mut()) {
                    pl.pos = p;
                }
            }),
            Fix::WidenTrack(id, w) => self.edit("Widen track", |a| {
                if let Some(t) = a.doc.board.tracks.iter_mut().find(|t| t.id == id) {
                    t.width = w;
                }
            }),
            Fix::PlaceOnBoard => self.run("pcb.place"),
            Fix::SetViaRules => {}
        }
    }

    pub fn set_tool(&mut self, t: Tool) {
        self.tool = t;
        self.wire = None;
        self.route = None;
        self.drag = None;
        if t != Tool::Place {
            self.placing = None;
        }
        if t != Tool::Measure {
            self.measure = None;
        }
    }

    // ------------------------------------------------------------ commands

    pub fn cmd_enabled(&self, id: &str) -> bool {
        let editor = self.screen == Screen::Editor;
        match id {
            "file.new" | "file.home" | "view.theme" | "view.mode" | "view.palette" | "help.glossary" | "help.shortcuts" | "app.settings" | "file.import" => true,
            "app.console" => self.s.pro && editor,
            s if s.starts_with("tool.") => editor && matches!(self.view, View::Sch | View::Pcb) && {
                let sch_tools = ["tool.select", "tool.wire", "tool.label", "tool.noconnect", "tool.text", "tool.place", "tool.power"];
                let pcb_tools = ["tool.select", "tool.track", "tool.via", "tool.pour", "tool.outline", "tool.measure"];
                if self.view == View::Sch {
                    sch_tools.contains(&s)
                } else {
                    pcb_tools.contains(&s)
                }
            },
            s if s.starts_with("align.") => editor && self.s.pro && matches!(self.view, View::Sch | View::Pcb),
            "pcb.stackup" | "pcb.rules" | "sch.add_child" => editor && self.s.pro,
            _ => editor,
        }
    }

    pub fn key_for(&self, id: &str) -> String {
        if let Some(k) = self.s.keys.get(id) {
            return k.clone();
        }
        commands::find(id).map(|c| c.key.to_string()).unwrap_or_default()
    }

    pub fn run(&mut self, id: &str) {
        if !self.cmd_enabled(id) {
            if self.screen != Screen::Editor {
                self.toast("Open a project first.", self.ui.t.text2);
            } else if !self.s.pro && commands::find(id).map(|c| c.pro).unwrap_or(false) {
                self.toast("That is a professional tool — switch to Pro mode in the top bar to use it.", self.ui.t.tip);
            }
            return;
        }
        let t = self.ui.t;
        self.ran.insert(id.to_string());
        match id {
            "file.home" => {
                if self.dirty {
                    self.save();
                }
                self.home_list = storage::list_projects();
                self.screen = Screen::Home;
            }
            "file.new" => self.modal = Some(Modal::NewProject { name: "My first board".into(), template: 1, w: 50.0, h: 40.0, layers: 2, pro: self.s.pro }),
            "file.save" => self.save(),
            "file.version" => self.save_version(),
            "file.export_project" => {
                let dir = storage::projects_dir().join("Exports");
                let _ = std::fs::create_dir_all(&dir);
                let p = dir.join(format!("{}.{}", storage::safe_name(&self.doc.name), storage::EXT));
                match storage::save(&self.doc, &p) {
                    Ok(()) => self.toast(&format!("Exported to {}", p.display()), t.ok),
                    Err(e) => self.toast(&e, t.error),
                }
            }
            "file.import" | "file.import_kicad" => self.modal = Some(Modal::Import { path: String::new(), found: crate::engine::kicad::find_projects() }),
            "edit.undo" => self.undo(),
            "edit.redo" => self.redo(),
            "edit.delete" => {
                let sel = self.sel.clone();
                self.edit("Delete", |a| {
                    ops::delete(&mut a.doc, &sel);
                });
                self.sel.clear();
            }
            "edit.select_all" => self.select_all(),
            "edit.rotate" => self.rotate_sel(),
            "edit.mirror" => self.mirror_sel(),
            "edit.duplicate" => self.duplicate_sel(),
            "edit.escape" => {
                if self.tool != Tool::Select || self.route.is_some() || self.wire.is_some() {
                    self.finish_route();
                    self.set_tool(Tool::Select);
                } else {
                    self.sel.clear();
                    self.highlight_net = None;
                }
            }
            "view.sch" => self.view = View::Sch,
            "view.pcb" => self.view = View::Pcb,
            "view.3d" => self.view = View::D3,
            "view.mfg" => self.view = View::Mfg,
            "view.fit" => {
                if self.view == View::Pcb {
                    self.fit_pcb()
                } else {
                    self.fit_sch()
                }
            }
            "view.zoom_in" => {
                let c = vec2(self.canvas.x + self.canvas.w / 2.0, self.canvas.y + self.canvas.h / 2.0);
                self.zoom_at(1.25, c)
            }
            "view.zoom_out" => {
                let c = vec2(self.canvas.x + self.canvas.w / 2.0, self.canvas.y + self.canvas.h / 2.0);
                self.zoom_at(0.8, c)
            }
            "view.theme" => {
                self.s.dark = !self.s.dark;
                self.ui.t = if self.s.dark { Theme::dark() } else { Theme::light() };
                self.s.save();
            }
            "view.mode" => {
                self.s.pro = !self.s.pro;
                self.s.save();
                self.toast(if self.s.pro { "Professional mode: advanced tools are now visible." } else { "Beginner mode: only the essentials are shown." }, t.tip);
            }
            "view.palette" => self.palette = Some((String::new(), 0)),
            "view.left" => {
                self.s.left_open = !self.s.left_open;
                self.s.save();
            }
            "view.right" => {
                self.s.right_open = !self.s.right_open;
                self.s.save();
            }
            "view.ratsnest" => self.show_ratsnest = !self.show_ratsnest,
            "tool.select" => self.set_tool(Tool::Select),
            "tool.wire" => self.set_tool(Tool::Wire),
            "tool.label" => self.set_tool(Tool::Label),
            "tool.noconnect" => self.set_tool(Tool::NoConnect),
            "tool.text" => self.set_tool(Tool::Text),
            "tool.place" => {
                self.s.left_open = true;
                self.s.panel_right.insert("library".into(), false);
                self.left_tab = "library".into();
                self.ui.focus_next = Some("lib.search".into());
            }
            "tool.power" => self.start_place("pwr-gnd"),
            "tool.track" => {
                self.set_tool(Tool::Track);
                if !self.active_layer.is_copper() {
                    self.active_layer = Layer::TopCu;
                }
            }
            "tool.via" => self.set_tool(Tool::Via),
            "tool.pour" => self.set_tool(Tool::Pour),
            "tool.outline" => self.set_tool(Tool::Outline),
            "tool.measure" => self.set_tool(Tool::Measure),
            "sch.annotate" => {
                let mut n = 0;
                self.edit("Renumber parts", |a| n = ops::annotate_all(&mut a.doc, &a.lib));
                self.toast(&format!("Renumbered {} part(s)", n), t.ok);
            }
            "sch.erc" => {
                self.refresh(true);
                self.issue_filter = 1;
                self.show_panel("issues");
                let (e, w) = (self.d.erc.iter().filter(|i| i.sev == Severity::Error).count(), self.d.erc.iter().filter(|i| i.sev == Severity::Warning).count());
                self.toast(&if e + w == 0 { "Schematic check passed — no problems found.".to_string() } else { format!("Schematic check: {} error(s), {} warning(s)", e, w) }, if e > 0 { t.error } else if w > 0 { t.warn } else { t.ok });
            }
            "sch.add_sheet" | "sch.add_child" => {
                let child = id == "sch.add_child";
                let parent = if child { Some(self.sheet) } else { None };
                let mut new_id = 0;
                self.edit("Add sheet", |a| {
                    let sid = a.doc.new_id();
                    let n = a.doc.sheets.len() + 1;
                    a.doc.sheets.push(Sheet { id: sid, name: format!("Sheet {}", n), parent, wires: vec![], labels: vec![], noconnects: vec![], texts: vec![] });
                    new_id = sid;
                });
                self.sheet = new_id;
                self.view = View::Sch;
                self.toast("Sheet added. Use net labels with the same name to connect between sheets.", t.tip);
            }
            "pcb.update" => {
                let mut r = (0, 0);
                self.edit("Update board", |a| r = ops::update_board(&mut a.doc, &a.lib));
                self.view = View::Pcb;
                self.refresh(true);
                self.toast(&format!("Board updated: {} new part(s) placed below the board, {} removed", r.0, r.1), t.ok);
                if r.0 > 0 {
                    self.fit_pcb();
                }
            }
            "pcb.place" => {
                let mut n = 0;
                self.edit("Place parts on board", |a| n = ops::place_on_board(&mut a.doc, &a.lib));
                self.view = View::Pcb;
                self.toast(&format!("Arranged {} part(s) on the board", n), t.ok);
                self.fit_pcb();
            }
            "pcb.drc" => {
                self.refresh(true);
                self.issue_filter = 2;
                self.show_panel("issues");
                let e = self.d.drc.iter().filter(|i| i.sev == Severity::Error).count();
                let w = self.d.drc.iter().filter(|i| i.sev == Severity::Warning).count();
                self.toast(&if e + w == 0 { "Board check passed — ready for manufacturing checks.".to_string() } else { format!("Board check: {} error(s), {} warning(s)", e, w) }, if e > 0 { t.error } else if w > 0 { t.warn } else { t.ok });
            }
            "pcb.layer" => {
                let cl = self.doc.board.copper();
                let i = cl.iter().position(|l| *l == self.active_layer).map(|i| (i + 1) % cl.len()).unwrap_or(0);
                self.active_layer = cl[i];
                if let Some(r) = self.route.as_mut() {
                    r.layer = cl[i];
                }
            }
            "pcb.highlight" => {
                let net = self.sel_net();
                self.highlight_net = if net.is_some() && net != self.highlight_net { net } else { None };
            }
            "pcb.gnd_pour" => {
                let outline = self.doc.board.outline.clone();
                let layer = if self.active_layer.is_copper() { self.active_layer } else { Layer::BotCu };
                let net = if self.d.net.nets.iter().any(|n| n.name == self.pour_net) { self.pour_net.clone() } else { "GND".into() };
                let inset = self.doc.rules.edge_clearance;
                let bb = Bx::new(outline.iter().fold(pt(f32::MAX, f32::MAX), |a, p| pt(a.x.min(p.x), a.y.min(p.y))), outline.iter().fold(pt(f32::MIN, f32::MIN), |a, p| pt(a.x.max(p.x), a.y.max(p.y))));
                if outline.len() >= 3 {
                    self.edit("Add ground pour", |a| {
                        let id = a.doc.new_id();
                        let poly = if outline.len() == 4 { bb.grow(-inset).corners().to_vec() } else { outline.clone() };
                        a.doc.board.pours.push(Pour { id, poly, layer, net: net.clone(), name: format!("{} pour", net) });
                    });
                    self.toast(&format!("{} pour added on {}", net, layer.name()), t.ok);
                }
            }
            "pcb.stackup" => self.modal = Some(Modal::Stackup),
            "pcb.rules" => self.modal = Some(Modal::Rules),
            "align.left" | "align.top" | "align.hcenter" | "align.distx" | "align.disty" => {
                let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
                if ids.len() < 2 {
                    self.toast("Select two or more parts to align them.", t.text2);
                    return;
                }
                let how = match id {
                    "align.left" => ops::Align::Left,
                    "align.top" => ops::Align::Top,
                    "align.hcenter" => ops::Align::CenterX,
                    "align.distx" => ops::Align::DistributeX,
                    _ => ops::Align::DistributeY,
                };
                let pcb = self.view == View::Pcb;
                self.edit("Align", |a| ops::align(&mut a.doc, &ids, how, pcb));
            }
            "mfg.export" => self.export_package(),
            "mfg.step" | "mfg.obj" => {
                let dir = self.out_dir();
                let _ = std::fs::create_dir_all(&dir);
                let (name, data) = if id == "mfg.step" {
                    (format!("{}.step", storage::safe_name(&self.doc.name)), crate::engine::export::step(&self.doc, &self.lib))
                } else {
                    (format!("{}.obj", storage::safe_name(&self.doc.name)), crate::engine::export::obj(&self.doc, &self.lib))
                };
                match std::fs::write(dir.join(&name), data) {
                    Ok(()) => self.toast(&format!("Saved {} in {}", name, dir.display()), t.ok),
                    Err(e) => self.toast(&format!("Could not write {}: {}", name, e), t.error),
                }
            }
            "help.tutorial" => {
                if self.screen != Screen::Editor {
                    self.new_from_template("led", "Tutorial board");
                }
                self.tutorial = Some((0, false));
            }
            "help.glossary" => self.modal = Some(Modal::Glossary { q: String::new() }),
            "help.shortcuts" | "app.settings" => self.modal = Some(Modal::Settings { rebinding: None }),
            "app.console" => self.modal = Some(Modal::Console),
            "part.create" => {
                self.modal = Some(Modal::PartCreator(PartDraft { name: "My sensor".into(), prefix: "U".into(), value: "SENSOR".into(), pins: "VCC, GND, SDA, SCL".into(), package: 0, mpn: String::new(), manufacturer: String::new(), description: String::new(), save_to_library: true }))
            }
            _ => {}
        }
    }

    pub fn out_dir(&self) -> PathBuf {
        let base = self.path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(storage::projects_dir);
        base.join(format!("{} - manufacturing", storage::safe_name(&self.doc.name)))
    }

    pub fn export_package(&mut self) {
        self.refresh(true);
        let dir = self.out_dir();
        match crate::engine::export::write_package(&dir, &self.doc, &self.lib, self.d.cu()) {
            Ok(files) => {
                self.toast(&format!("Exported {} files to {}", files.len(), dir.display()), self.ui.t.ok);
                self.export_result = Some((dir, files));
            }
            Err(e) => self.toast(&format!("Export failed: {}. Check that the folder is not open in another program.", e), self.ui.t.error),
        }
    }

    pub fn show_panel(&mut self, id: &str) {
        let right = *self.s.panel_right.get(id).unwrap_or(&false);
        if right {
            self.s.right_open = true;
            self.right_tab = id.to_string();
        } else {
            self.s.left_open = true;
            self.left_tab = id.to_string();
        }
    }

    pub fn start_place(&mut self, part: &str) {
        if self.view != View::Sch {
            self.view = View::Sch;
        }
        self.set_tool(Tool::Place);
        self.placing = Some(part.to_string());
        self.ghost_rot = 0;
    }

    pub fn sel_net(&self) -> Option<String> {
        for s in &self.sel {
            match s {
                Sel::Track(id) => return self.doc.board.tracks.iter().find(|t| t.id == *id).map(|t| t.net.clone()),
                Sel::Via(id) => return self.doc.board.vias.iter().find(|t| t.id == *id).map(|t| t.net.clone()),
                Sel::Pour(id) => return self.doc.board.pours.iter().find(|t| t.id == *id).map(|t| t.net.clone()),
                Sel::Wire(id) => return self.d.net.wire_net.get(id).cloned(),
                Sel::Label(id) => return self.d.net.label_net.get(id).cloned(),
                _ => {}
            }
        }
        None
    }

    fn select_all(&mut self) {
        self.sel.clear();
        if self.view == View::Pcb {
            for c in &self.doc.components {
                if c.pcb.is_some() {
                    self.sel.push(Sel::Comp(c.id));
                }
            }
            for t in &self.doc.board.tracks {
                self.sel.push(Sel::Track(t.id));
            }
            for v in &self.doc.board.vias {
                self.sel.push(Sel::Via(v.id));
            }
        } else {
            for c in self.doc.components.iter().filter(|c| c.sheet == self.sheet) {
                self.sel.push(Sel::Comp(c.id));
            }
            if let Some(sh) = self.doc.sheet(self.sheet) {
                self.sel.extend(sh.wires.iter().map(|w| Sel::Wire(w.id)));
                self.sel.extend(sh.labels.iter().map(|w| Sel::Label(w.id)));
            }
        }
    }

    fn rotate_sel(&mut self) {
        if self.tool == Tool::Place {
            self.ghost_rot = (self.ghost_rot + 1) % 4;
            return;
        }
        let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
        if ids.is_empty() {
            return;
        }
        let pcb = self.view == View::Pcb;
        self.edit("Rotate", |a| {
            for id in &ids {
                if let Some(c) = a.doc.comp_mut(*id) {
                    if pcb {
                        if let Some(p) = c.pcb.as_mut() {
                            if !p.locked {
                                p.rot = (p.rot + 1) % 4;
                            }
                        }
                    } else {
                        c.rot = (c.rot + 1) % 4;
                    }
                }
            }
        });
    }

    fn mirror_sel(&mut self) {
        let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
        if ids.is_empty() {
            return;
        }
        let pcb = self.view == View::Pcb;
        self.edit(if pcb { "Flip to other side" } else { "Mirror" }, |a| {
            for id in &ids {
                if let Some(c) = a.doc.comp_mut(*id) {
                    if pcb {
                        if let Some(p) = c.pcb.as_mut() {
                            p.bottom = !p.bottom;
                        }
                    } else {
                        c.mirror = !c.mirror;
                    }
                }
            }
        });
    }

    fn duplicate_sel(&mut self) {
        let ids: Vec<Id> = self.sel.iter().filter_map(|s| if let Sel::Comp(i) = s { Some(*i) } else { None }).collect();
        if ids.is_empty() || self.view != View::Sch {
            return;
        }
        let mut new_sel = vec![];
        self.edit("Duplicate", |a| {
            for id in &ids {
                let Some(c) = a.doc.comp(*id).cloned() else { continue };
                let nid = a.doc.new_id();
                let mut n = c.clone();
                n.id = nid;
                n.pos = c.pos + pt(40.0, 40.0);
                n.pcb = None;
                a.doc.components.push(n);
                ops::annotate_one(&mut a.doc, &a.lib, nid);
                new_sel.push(Sel::Comp(nid));
            }
        });
        self.sel = new_sel;
    }

    pub fn finish_route(&mut self) {
        if let Some(r) = self.route.take() {
            if !r.tracks.is_empty() || !r.vias.is_empty() {
                let before = self.snapshot();
                self.doc.board.tracks.extend(r.tracks);
                self.doc.board.vias.extend(r.vias);
                self.commit("Route track", before);
            }
        }
        if let Some(w) = self.wire.take() {
            let _ = w;
        }
    }

    // ------------------------------------------------------------ shortcuts

    fn shortcuts(&mut self) {
        if self.ui.typing() {
            return;
        }
        let inp = self.ui.inp.clone();
        if let Some(Modal::Settings { rebinding: Some(cmd) }) = &self.modal {
            let cmd = cmd.clone();
            for k in &inp.keys {
                if matches!(k, KeyCode::LeftControl | KeyCode::RightControl | KeyCode::LeftShift | KeyCode::RightShift | KeyCode::LeftAlt | KeyCode::RightAlt) {
                    continue;
                }
                if let Some(s) = commands::chord_string(inp.ctrl, inp.shift, inp.alt, *k) {
                    if *k == KeyCode::Escape && !inp.ctrl {
                        self.modal = Some(Modal::Settings { rebinding: None });
                        return;
                    }
                    let clash: Vec<String> = COMMANDS.iter().filter(|c| c.id != cmd && self.key_for(c.id) == s).map(|c| c.id.to_string()).collect();
                    for c in clash {
                        self.s.keys.insert(c, String::new());
                    }
                    self.s.keys.insert(cmd.clone(), s.clone());
                    self.s.save();
                    self.modal = Some(Modal::Settings { rebinding: None });
                    self.toast(&format!("Shortcut set to {}", commands::pretty(&s)), self.ui.t.ok);
                    return;
                }
            }
            return;
        }
        if self.modal.is_some() || self.palette.is_some() {
            if inp.key(KeyCode::Escape) {
                self.modal = None;
                self.palette = None;
            }
            return;
        }
        for k in &inp.keys {
            for c in COMMANDS {
                let ks = self.key_for(c.id);
                let Some(ch) = commands::parse(&ks) else { continue };
                if ch.key == *k && ch.ctrl == inp.ctrl && ch.shift == inp.shift && ch.alt == inp.alt {
                    // Track tool: V inside a route drops a via instead.
                    if c.id == "tool.via" && self.route.is_some() {
                        self.route_via();
                        return;
                    }
                    if c.id == "edit.delete" && self.route.is_some() {
                        continue;
                    }
                    self.run(c.id);
                    return;
                }
            }
            if *k == KeyCode::Backspace && self.route.is_some() {
                if let Some(r) = self.route.as_mut() {
                    if r.tracks.pop().is_some() {
                        r.pts.pop();
                    }
                }
            }
            if *k == KeyCode::Space && self.wire.is_some() {
                self.wire_hfirst = !self.wire_hfirst;
            }
            if *k == KeyCode::Y && inp.ctrl && inp.shift {
                self.redo();
            }
        }
        if inp.ctrl && inp.shift && inp.key(KeyCode::Z) {
            self.redo();
        }
    }

    pub fn route_via(&mut self) {
        let rules = self.doc.rules.clone();
        let cl = self.doc.board.copper();
        let id = self.doc.new_id();
        if let Some(r) = self.route.as_mut() {
            let p = *r.pts.last().unwrap();
            r.vias.push(Via { id, pos: p, dia: rules.via_dia, drill: rules.via_drill, net: r.net.clone() });
            let next = if r.layer == Layer::TopCu { *cl.last().unwrap() } else { Layer::TopCu };
            r.layer = next;
            self.active_layer = next;
        }
    }

    // ------------------------------------------------------------ frame

    pub fn frame(&mut self, inp: Input) {
        self.frame += 1;
        self.ui.begin(inp);
        clear_background(self.ui.t.bg);
        self.shortcuts();
        // Files dropped onto the window: CADCraft projects or KiCad projects.
        for f in macroquad::input::get_dropped_files() {
            if let Some(p) = f.path {
                if let Err(e) = self.import_path(&p) {
                    self.toast(&e, self.ui.t.error);
                }
                break;
            }
        }
        self.refresh(false);
        self.autosave();
        match self.screen {
            Screen::Home => self.draw_home(),
            Screen::Editor => self.draw_editor(),
        }
        self.ui.layer = 1;
        self.draw_tutorial();
        self.draw_palette();
        self.draw_modal();
        self.draw_toasts();
        self.ui.draw_tooltip();
        self.ui.layer = 0;
        if self.ui.cursor_hand {
            macroquad::miniquad::window::set_mouse_cursor(macroquad::miniquad::CursorIcon::Pointer);
        } else {
            macroquad::miniquad::window::set_mouse_cursor(macroquad::miniquad::CursorIcon::Default);
        }
    }

    fn draw_toasts(&mut self) {
        let now = get_time();
        self.toasts.retain(|t| t.until > now);
        let t = self.ui.t;
        let mut y = screen_height() - 46.0;
        for toast in self.toasts.iter().rev() {
            let w = self.ui.text_w(&toast.text, 13.0) + 40.0;
            let r = Rect::new((screen_width() - w) / 2.0, y - 34.0, w, 34.0);
            self.ui.rrect(Rect::new(r.x, r.y + 2.0, r.w, r.h), 8.0, Color::new(0.0, 0.0, 0.0, 0.2));
            self.ui.rrect(r, 8.0, t.raised);
            self.ui.rrect_line(r, 8.0, 1.0, t.line);
            draw_circle(r.x + 16.0, r.y + 17.0, 4.0, toast.color);
            self.ui.text(&toast.text, r.x + 28.0, r.y + 17.0, 13.0, t.text);
            y -= 42.0;
        }
    }

    fn draw_editor(&mut self) {
        let t = self.ui.t;
        let sw = screen_width();
        let sh = screen_height();
        let top = 46.0;
        let status = 26.0;
        self.draw_topbar(Rect::new(0.0, 0.0, sw, top));
        let body = Rect::new(0.0, top, sw, sh - top - status);
        let editing = matches!(self.view, View::Sch | View::Pcb);
        let rail = if editing { 46.0 } else { 0.0 };
        let (lw, rw) = if editing { self.dock_widths() } else { (0.0, 0.0) };
        let left = Rect::new(rail, body.y, lw, body.h);
        let right = Rect::new(sw - rw, body.y, rw, body.h);
        self.canvas = Rect::new(rail + lw, body.y, sw - rail - lw - rw, body.h);
        match self.view {
            View::Sch => self.draw_sch(),
            View::Pcb => self.draw_pcb(),
            View::D3 => self.draw_3d(),
            View::Mfg => self.draw_mfg(),
        }
        if editing {
            self.draw_rail(Rect::new(0.0, body.y, rail, body.h));
            self.draw_context_bar();
            if lw > 0.0 {
                self.draw_dock(left, false);
            }
            if rw > 0.0 {
                self.draw_dock(right, true);
            }
            self.ui.drawn.insert("toolbar", true);
        }
        self.draw_status(Rect::new(0.0, sh - status, sw, status));
        let _ = t;
    }

    fn draw_topbar(&mut self, r: Rect) {
        let t = self.ui.t;
        self.ui.rect(r, t.panel);
        self.ui.hline(r.x, r.x + r.w, r.y + r.h - 0.5, t.line);
        // Mark
        let m = vec2(22.0, r.y + r.h / 2.0);
        self.ui.logo(m, 26.0);
        if self.ui.clicked(Rect::new(6.0, r.y + 6.0, 32.0, 32.0)) {
            self.run("file.home");
        }
        if self.ui.hover(Rect::new(6.0, r.y + 6.0, 32.0, 32.0)) {
            self.ui.tooltip("home", "Project dashboard", "All projects, templates and tutorials.", "");
        }
        let mut name = self.doc.name.clone();
        if self.dirty {
            name.push_str(" •");
        }
        self.ui.text_b(&name, 44.0, r.y + r.h / 2.0, 14.0, t.text);
        let mut x = 44.0 + self.ui.text_wb(&name, 14.0) + 22.0;
        // View tabs
        let tabs = [(View::Sch, "Schematic", Icon::Schematic, "view.sch"), (View::Pcb, "Board", Icon::Board, "view.pcb"), (View::D3, "3D", Icon::Cube, "view.3d"), (View::Mfg, "Manufacture", Icon::Factory, "view.mfg")];
        for (v, label, icon, cmd) in tabs {
            let w = self.ui.text_w(label, 13.5) + 40.0;
            let tr = Rect::new(x, r.y + 7.0, w, r.h - 14.0);
            let h = self.ui.hover(tr);
            let on = self.view == v;
            if on {
                self.ui.rrect(tr, 6.0, t.raised);
                self.ui.rrect_line(tr, 6.0, 1.0, t.line);
            } else if h {
                self.ui.rrect(tr, 6.0, t.hover);
            }
            super::icons::draw(icon, vec2(tr.x + 15.0, tr.y + tr.h / 2.0), 7.0, if on { t.accent } else { t.text2 });
            self.ui.text(label, tr.x + 27.0, tr.y + tr.h / 2.0, 13.5, if on { t.text } else { t.text2 });
            self.ui.anchor(&format!("tab.{}", cmd), tr);
            if h {
                let c = commands::find(cmd).unwrap();
                let key = commands::pretty(&self.key_for(cmd));
                self.ui.tooltip(cmd, c.title, c.desc, &key);
            }
            if self.ui.clicked(tr) {
                self.run(cmd);
            }
            x += w + 4.0;
        }
        // Right side: search, mode, theme, help, settings
        let mut rx = r.x + r.w - 10.0;
        let ib = |rx: &mut f32| {
            *rx -= 32.0;
            Rect::new(*rx, r.y + 7.0, 32.0, 32.0)
        };
        let b = ib(&mut rx);
        if self.ui.icon_button(b, Icon::Settings, false, "Settings", "Theme, units, autosave, live checks and keyboard shortcuts.", &commands::pretty(&self.key_for("app.settings"))) {
            self.run("app.settings");
        }
        let b = ib(&mut rx);
        if self.ui.icon_button(b, Icon::Help, self.tutorial.is_some(), "Help & tutorial", "Start the guided first-board tutorial. Hover any tool for an explanation.", &commands::pretty(&self.key_for("help.tutorial"))) {
            if self.tutorial.is_some() {
                self.tutorial = None
            } else {
                self.run("help.tutorial")
            }
        }
        let b = ib(&mut rx);
        if self.ui.icon_button(b, if self.s.dark { Icon::Sun } else { Icon::Moon }, false, "Light / dark theme", "", &commands::pretty(&self.key_for("view.theme"))) {
            self.run("view.theme");
        }
        rx -= 8.0;
        let mw = 168.0;
        rx -= mw;
        let mr = Rect::new(rx, r.y + 8.0, mw, 30.0);
        if let Some(i) = self.ui.segmented(mr, &["Beginner", "Pro"], if self.s.pro { 1 } else { 0 }) {
            if (i == 1) != self.s.pro {
                self.run("view.mode");
            }
        }
        if self.ui.hover(mr) {
            self.ui.tooltip("mode", "Experience level", "Beginner keeps the interface simple with extra guidance. Pro reveals stackup, net classes, length matching, batch editing, alignment and scripting.", &commands::pretty(&self.key_for("view.mode")));
        }
        // Search box (opens palette)
        let sw = 260.0f32.min(rx - x - 20.0);
        if sw > 120.0 {
            let sr = Rect::new(rx - sw - 12.0, r.y + 8.0, sw, 30.0);
            let h = self.ui.hover(sr);
            self.ui.rrect(sr, 6.0, if h { t.hover } else { t.panel2 });
            self.ui.rrect_line(sr, 6.0, 1.0, t.line);
            super::icons::draw(Icon::Search, vec2(sr.x + 16.0, sr.y + 15.0), 7.0, t.text3);
            self.ui.text("Search commands, parts, nets…", sr.x + 30.0, sr.y + 15.0, 13.0, t.text3);
            let k = commands::pretty(&self.key_for("view.palette"));
            self.ui.text_r(&k, sr.x + sr.w - 10.0, sr.y + 15.0, 11.5, t.text3);
            if h {
                self.ui.cursor_hand = true;
            }
            if self.ui.clicked(sr) {
                self.run("view.palette");
            }
            self.ui.anchor("search", sr);
        }
    }

    fn draw_rail(&mut self, r: Rect) {
        let t = self.ui.t;
        self.ui.rect(r, t.panel);
        self.ui.vline(r.x + r.w - 0.5, r.y, r.y + r.h, t.line);
        let tools: Vec<(Tool, Icon, &str)> = if self.view == View::Sch {
            vec![(Tool::Select, Icon::Select, "tool.select"), (Tool::Place, Icon::Part, "tool.place"), (Tool::Wire, Icon::Wire, "tool.wire"), (Tool::Label, Icon::Label, "tool.label"), (Tool::Place, Icon::Ground, "tool.power"), (Tool::NoConnect, Icon::NoConnect, "tool.noconnect"), (Tool::Text, Icon::Text, "tool.text")]
        } else {
            vec![(Tool::Select, Icon::Select, "tool.select"), (Tool::Track, Icon::Track, "tool.track"), (Tool::Via, Icon::Via, "tool.via"), (Tool::Pour, Icon::Pour, "tool.pour"), (Tool::Outline, Icon::Outline, "tool.outline"), (Tool::Measure, Icon::Measure, "tool.measure")]
        };
        let mut y = r.y + 8.0;
        for (tool, icon, cmd) in tools {
            let b = Rect::new(r.x + 6.0, y, 34.0, 34.0);
            let c = commands::find(cmd).unwrap();
            let active = self.tool == tool && (cmd != "tool.power" || self.placing.as_deref() == Some("pwr-gnd")) && !(cmd == "tool.place" && self.placing.as_deref() == Some("pwr-gnd"));
            let key = commands::pretty(&self.key_for(cmd));
            self.ui.anchor(cmd, b);
            if self.ui.icon_button(b, icon, active, c.title, c.desc, &key) {
                self.run(cmd);
            }
            y += 38.0;
        }
        y += 6.0;
        self.ui.hline(r.x + 10.0, r.x + r.w - 10.0, y, t.line);
        y += 8.0;
        let actions: Vec<(Icon, &str)> = if self.view == View::Sch { vec![(Icon::Annotate, "sch.annotate"), (Icon::Zap, "sch.erc")] } else { vec![(Icon::Sync, "pcb.update"), (Icon::Shield, "pcb.drc"), (Icon::Layers, "pcb.layer")] };
        for (icon, cmd) in actions {
            let b = Rect::new(r.x + 6.0, y, 34.0, 34.0);
            let c = commands::find(cmd).unwrap();
            let key = commands::pretty(&self.key_for(cmd));
            self.ui.anchor(cmd, b);
            if self.ui.icon_button(b, icon, false, c.title, c.desc, &key) {
                self.run(cmd);
            }
            y += 38.0;
        }
        // Bottom: undo/redo, fit
        let mut by = r.y + r.h - 42.0;
        for (icon, cmd) in [(Icon::Fit, "view.fit"), (Icon::Redo, "edit.redo"), (Icon::Undo, "edit.undo")] {
            let b = Rect::new(r.x + 6.0, by, 34.0, 34.0);
            let c = commands::find(cmd).unwrap();
            let mut desc = c.desc.to_string();
            if cmd == "edit.undo" {
                if let Some(l) = self.hist.undo_label() {
                    desc = format!("Undo “{}”", l);
                }
            }
            if cmd == "edit.redo" {
                if let Some(l) = self.hist.redo_label() {
                    desc = format!("Redo “{}”", l);
                }
            }
            let key = commands::pretty(&self.key_for(cmd));
            if self.ui.icon_button(b, icon, false, c.title, &desc, &key) {
                self.run(cmd);
            }
            by -= 38.0;
        }
    }

    fn draw_dock(&mut self, r: Rect, right_side: bool) {
        let t = self.ui.t;
        self.ui.rect(r, t.panel);
        if right_side {
            self.ui.vline(r.x + 0.5, r.y, r.y + r.h, t.line);
        } else {
            self.ui.vline(r.x + r.w - 0.5, r.y, r.y + r.h, t.line);
        }
        let all = [("library", "Library", Icon::Library), ("project", "Project", Icon::Folder), ("layers", "Layers", Icon::Layers), ("inspector", "Inspector", Icon::Inspector), ("issues", "Issues", Icon::Issues)];
        let panels: Vec<_> = all.iter().filter(|(id, _, _)| *self.s.panel_right.get(*id).unwrap_or(&false) == right_side).filter(|(id, _, _)| *id != "layers" || self.view == View::Pcb).collect();
        if panels.is_empty() {
            self.ui.text_c("Drag panels here with ⇄", r.x + r.w / 2.0, r.y + 40.0, 12.0, t.text3);
            return;
        }
        let cur = if right_side { self.right_tab.clone() } else { self.left_tab.clone() };
        let cur = if panels.iter().any(|p| p.0 == cur) { cur } else { panels[0].0.to_string() };
        // Tab strip
        let th = 38.0;
        let mut x = r.x + 8.0;
        let (e, w) = self.counts();
        for (id, label, icon) in &panels {
            let mut text = label.to_string();
            if *id == "issues" && e + w > 0 {
                text = format!("{} {}", label, e + w);
            }
            let tw = self.ui.text_w(&text, 13.0) + 32.0;
            let tr = Rect::new(x, r.y + 6.0, tw, th - 10.0);
            let on = *id == cur;
            let h = self.ui.hover(tr);
            if on {
                self.ui.rrect(tr, 5.0, t.raised);
            } else if h {
                self.ui.rrect(tr, 5.0, t.hover);
            }
            super::icons::draw(*icon, vec2(tr.x + 13.0, tr.y + tr.h / 2.0), 6.0, if on { t.accent } else { t.text3 });
            self.ui.text(&text, tr.x + 24.0, tr.y + tr.h / 2.0, 13.0, if on { t.text } else { t.text2 });
            self.ui.anchor(&format!("panel.{}", id), tr);
            if self.ui.clicked(tr) {
                if right_side {
                    self.right_tab = id.to_string();
                } else {
                    self.left_tab = id.to_string();
                }
            }
            x += tw + 2.0;
        }
        // Move panel to the other side / collapse
        let mv = Rect::new(r.x + r.w - 58.0, r.y + 8.0, 24.0, 24.0);
        if self.ui.icon_button(mv, Icon::Swap, false, "Move panel to the other side", "Customise your workspace: dock this panel on the other side of the canvas.", "") {
            self.s.panel_right.insert(cur.clone(), !right_side);
            if right_side {
                self.left_tab = cur.clone();
                self.s.left_open = true;
            } else {
                self.right_tab = cur.clone();
                self.s.right_open = true;
            }
            self.s.save();
        }
        let cl = Rect::new(r.x + r.w - 30.0, r.y + 8.0, 24.0, 24.0);
        if self.ui.icon_button(cl, Icon::Close, false, "Hide panel", "Bring it back with the panel buttons in the status bar.", &commands::pretty(&self.key_for(if right_side { "view.right" } else { "view.left" }))) {
            self.run(if right_side { "view.right" } else { "view.left" });
        }
        self.ui.hline(r.x, r.x + r.w, r.y + th, t.line);
        let content = Rect::new(r.x, r.y + th + 1.0, r.w, r.h - th - 1.0);
        self.ui.clip(content);
        match cur.as_str() {
            "library" => self.panel_library(content),
            "project" => self.panel_project(content),
            "layers" => self.panel_layers(content),
            "inspector" => self.panel_inspector(content),
            _ => self.panel_issues(content),
        }
        self.ui.unclip();
        // Splitter
        let sx = if right_side { r.x } else { r.x + r.w };
        let sr = Rect::new(sx - 3.0, r.y, 6.0, r.h);
        if self.ui.hover(sr) || self.resizing == Some(right_side) {
            draw_line(sx, r.y, sx, r.y + r.h, 2.0, t.accent);
            if self.ui.inp.pressed[0] && self.ui.hover(sr) {
                self.resizing = Some(right_side);
            }
        }
        if self.resizing == Some(right_side) {
            if self.ui.inp.down[0] {
                let mx = self.ui.inp.mouse.x;
                if right_side {
                    self.s.right_w = (screen_width() - mx).clamp(220.0, 560.0);
                } else {
                    self.s.left_w = (mx - 46.0).clamp(220.0, 560.0);
                }
            } else {
                self.resizing = None;
                self.s.save();
            }
        }
    }

    fn draw_status(&mut self, r: Rect) {
        let t = self.ui.t;
        self.ui.rect(r, t.panel);
        self.ui.hline(r.x, r.x + r.w, r.y + 0.5, t.line);
        let cy = r.y + r.h / 2.0;
        let mut x = 12.0;
        if matches!(self.view, View::Sch | View::Pcb) {
            let hint = if self.s.show_hints || self.s.pro { self.tool.hint(self.s.pro) } else { "" };
            let lines = self.ui.wrap(hint, (r.w * 0.5).max(200.0), 12.0);
            let h = lines.first().cloned().unwrap_or_default();
            let h = if lines.len() > 1 { format!("{}…", h) } else { h };
            self.ui.text(&h, x, cy, 12.0, t.text2);
            if lines.len() > 1 && self.ui.hover(Rect::new(x, r.y, self.ui.text_w(&h, 12.0), r.h)) {
                self.ui.tooltip("hint", "How to use this tool", hint, "");
            }
        }
        // Right side items
        let mut rx = r.w - 10.0;
        let (e, w) = self.counts();
        let txt = if e + w == 0 { "No issues".to_string() } else { format!("{} errors · {} warnings", e, w) };
        let tw = self.ui.text_w(&txt, 12.0) + 22.0;
        rx -= tw;
        let ir = Rect::new(rx, r.y + 3.0, tw, r.h - 6.0);
        if self.ui.hover(ir) {
            self.ui.rrect(ir, 4.0, t.hover);
            self.ui.cursor_hand = true;
        }
        draw_circle(rx + 8.0, cy, 4.0, if e > 0 { t.error } else if w > 0 { t.warn } else { t.ok });
        self.ui.text(&txt, rx + 16.0, cy, 12.0, t.text2);
        if self.ui.clicked(ir) {
            self.show_panel("issues");
        }
        rx -= 16.0;
        let saved = if self.dirty { if self.status_msg == "Autosaved" { "Autosaved" } else { "Unsaved changes" } } else { "Saved" };
        rx -= self.ui.text_w(saved, 12.0);
        self.ui.text(saved, rx, cy, 12.0, t.text3);
        rx -= 16.0;
        if matches!(self.view, View::Sch | View::Pcb) {
            let p = self.cursor;
            let coord = if self.view == View::Pcb {
                if self.s.mil {
                    format!("X {:.0} mil  Y {:.0} mil", p.x / 0.0254, p.y / 0.0254)
                } else {
                    format!("X {:.2}  Y {:.2} mm", p.x, p.y)
                }
            } else {
                format!("X {:.0}  Y {:.0}", p.x, p.y)
            };
            rx -= self.ui.text_wm(&coord, 12.0);
            self.ui.text_mono(&coord, rx, cy, 12.0, t.text2);
            rx -= 16.0;
            if self.view == View::Pcb {
                let lay = self.active_layer.name();
                rx -= self.ui.text_w(lay, 12.0) + 16.0;
                draw_rectangle(rx, cy - 4.0, 8.0, 8.0, super::pcb::layer_color(self.active_layer, &t));
                self.ui.text(lay, rx + 12.0, cy, 12.0, t.text2);
                rx -= 16.0;
            }
            let grid = if self.view == View::Pcb { format!("Grid {} mm", fmt_num(self.s.pcb_grid)) } else { format!("Grid {}", fmt_num(self.s.sch_grid)) };
            rx -= self.ui.text_w(&grid, 12.0);
            let gr = Rect::new(rx - 4.0, r.y + 3.0, self.ui.text_w(&grid, 12.0) + 8.0, r.h - 6.0);
            if self.ui.hover(gr) {
                self.ui.rrect(gr, 4.0, t.hover);
                self.ui.tooltip("grid", "Snap grid", "Click to cycle the grid size. Parts and wires snap to it.", "");
            }
            if self.ui.clicked(gr) {
                if self.view == View::Pcb {
                    let opts = [0.05, 0.1, 0.25, 0.5, 1.0, 1.27, 2.54];
                    let i = opts.iter().position(|g| (*g - self.s.pcb_grid).abs() < 1e-4).map(|i| (i + 1) % opts.len()).unwrap_or(3);
                    self.s.pcb_grid = opts[i];
                } else {
                    let opts = [5.0, 10.0];
                    self.s.sch_grid = if self.s.sch_grid == opts[0] { opts[1] } else { opts[0] };
                }
                self.s.save();
            }
            self.ui.text(&grid, rx, cy, 12.0, t.text2);
            rx -= 10.0;
            // Panel toggles
            for (right, icon) in [(true, Icon::Panel), (false, Icon::Panel)] {
                rx -= 22.0;
                let b = Rect::new(rx, r.y + 2.0, 22.0, 22.0);
                let open = if right { self.s.right_open } else { self.s.left_open };
                if self.ui.icon_button(b, icon, open, if right { "Right panel" } else { "Left panel" }, "Show or hide this dock.", &commands::pretty(&self.key_for(if right { "view.right" } else { "view.left" }))) {
                    self.run(if right { "view.right" } else { "view.left" });
                }
            }
        }
        self.ui.drawn.insert("status", true);
        let _ = x;
        x = 0.0;
        let _ = x;
    }

    pub fn draw_canvas_bg(&self, color: Color) {
        let r = self.canvas;
        draw_rectangle(r.x, r.y, r.w, r.h, color);
    }
}
