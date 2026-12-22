//! Scripted self-test: drives the real UI with synthetic input and measures results
//! from the application's own state.

use super::app::*;
use super::kit::Input;
use crate::engine::geom::*;
use crate::engine::model::*;
use macroquad::prelude::*;

pub struct SelfTest {
    pub steps: Vec<(String, bool, String)>,
    r1_start: Pt,
    r1_screen: Vec2,
    rat: Option<(Pt, Pt)>,
    tracks0: usize,
    unrouted0: usize,
    pub done: bool,
}

impl SelfTest {
    pub fn new() -> SelfTest {
        SelfTest { steps: vec![], r1_start: pt(0.0, 0.0), r1_screen: vec2(0.0, 0.0), rat: None, tracks0: 0, unrouted0: 0, done: false }
    }

    fn base(app: &App) -> Input {
        let mut i = Input::default();
        i.time = get_time();
        i.dt = 1.0 / 60.0;
        i.mouse = vec2(app.canvas.x + app.canvas.w * 0.5, app.canvas.y + app.canvas.h * 0.6);
        i
    }

    fn key(app: &App, k: KeyCode, alt: bool, shift: bool) -> Input {
        let mut i = Self::base(app);
        i.keys = vec![k];
        i.keys_down = vec![k];
        i.alt = alt;
        i.shift = shift;
        i
    }

    /// Input for this frame, and bookkeeping after previous frames.
    pub fn input(&mut self, app: &mut App, f: u64) -> Input {
        match f {
            1 => {
                app.new_from_template("led", "Self test");
                app.path = None;
                Self::base(app)
            }
            10 => {
                let c = app.doc.comp_by_ref("R1").unwrap();
                self.r1_start = c.pos;
                self.r1_screen = app.w2s(c.pos);
                let mut i = Self::base(app);
                i.mouse = self.r1_screen;
                i.pressed[0] = true;
                i.down[0] = true;
                i
            }
            11..=19 => {
                let mut i = Self::base(app);
                i.mouse = self.r1_screen + vec2(0.0, (f - 10) as f32 * 8.0);
                i.down[0] = true;
                i
            }
            20 => {
                let mut i = Self::base(app);
                i.mouse = self.r1_screen + vec2(0.0, 72.0);
                i.released[0] = true;
                i
            }
            24 => {
                app.refresh(true);
                let c = app.doc.comp_by_ref("R1").unwrap();
                let moved = c.pos.dist(self.r1_start);
                let unconnected = app.d.net.unconnected_pins.len();
                self.steps.push((
                    "move".into(),
                    moved > 5.0 && unconnected == 0,
                    format!("dragged R1 {:.0} schematic units with the mouse; wires followed, {} unconnected pins afterwards", moved, unconnected),
                ));
                Self::key(app, KeyCode::Key2, true, false)
            }
            30 => Self::key(app, KeyCode::T, false, false),
            34 => {
                app.refresh(true);
                self.tracks0 = app.doc.board.tracks.len();
                self.unrouted0 = app.d.cu().unrouted;
                self.rat = app.d.cu().ratsnest.first().map(|(a, b, _)| (*a, *b));
                let mut i = Self::base(app);
                if let Some((a, _)) = self.rat {
                    i.mouse = app.w2s(a);
                    i.pressed[0] = true;
                    i.down[0] = true;
                }
                i
            }
            35 => {
                let mut i = Self::base(app);
                if let Some((a, _)) = self.rat {
                    i.mouse = app.w2s(a);
                    i.released[0] = true;
                }
                i
            }
            38 => {
                let mut i = Self::base(app);
                if let Some((_, b)) = self.rat {
                    i.mouse = app.w2s(b);
                    i.pressed[0] = true;
                    i.down[0] = true;
                }
                i
            }
            39 => {
                let mut i = Self::base(app);
                if let Some((_, b)) = self.rat {
                    i.mouse = app.w2s(b);
                    i.released[0] = true;
                }
                i
            }
            44 => Self::key(app, KeyCode::D, false, true),
            50 => {
                app.refresh(true);
                let tracks = app.doc.board.tracks.len();
                let unrouted = app.d.cu().unrouted;
                let ok = tracks > self.tracks0 && unrouted < self.unrouted0;
                self.steps.push((
                    "act".into(),
                    ok,
                    format!("routed a track with the Track tool by clicking two pads: {} → {} track segments, unrouted connections {} → {}; board check ran ({} findings)", self.tracks0, tracks, self.unrouted0, unrouted, app.d.drc.len()),
                ));
                Self::key(app, KeyCode::Z, false, false)
            }
            51 => {
                let mut i = Self::key(app, KeyCode::Z, false, false);
                i.keys = vec![];
                i.ctrl = true;
                i.keys = vec![KeyCode::Z];
                i
            }
            56 => {
                let tracks = app.doc.board.tracks.len();
                self.steps.push(("undo".into(), tracks == self.tracks0, format!("Ctrl+Z removed the route: {} track segments", tracks)));
                Self::key(app, KeyCode::Key3, true, false)
            }
            62 => {
                let ok3 = app.view == View::D3;
                self.steps.push(("view_3d".into(), ok3, "3D view rendered".into()));
                Self::key(app, KeyCode::Key4, true, false)
            }
            68 => {
                let okm = app.view == View::Mfg && !app.d.ready.is_empty();
                self.steps.push(("manufacturing".into(), okm, format!("manufacturing view rendered with {} readiness checks", app.d.ready.len())));
                Self::key(app, KeyCode::Key2, true, false)
            }
            74 => {
                let t = app.ui.drawn.get("toolbar").copied().unwrap_or(false);
                let s = app.ui.drawn.get("status").copied().unwrap_or(false);
                let p = app.ui.drawn.get("inspector").copied().unwrap_or(false) || app.ui.drawn.get("issues").copied().unwrap_or(false);
                let (e, w) = app.counts();
                self.steps.push((
                    "hud".into(),
                    t && s && p,
                    format!("tool rail {} , status bar {} (coordinates, grid, layer, {} errors / {} warnings), side panels {}", if t { "drawn" } else { "missing" }, if s { "drawn" } else { "missing" }, e, w, if p { "drawn" } else { "missing" }),
                ));
                self.done = true;
                Self::base(app)
            }
            _ => Self::base(app),
        }
    }

    pub fn json(&self) -> String {
        let steps: Vec<serde_json::Value> = self.steps.iter().map(|(s, p, d)| serde_json::json!({"step": s, "passed": p, "detail": d})).collect();
        serde_json::to_string_pretty(&serde_json::json!({"version": 1, "steps": steps})).unwrap_or_default()
    }
}

#[allow(dead_code)]
fn unused(_: &Sel) {}
