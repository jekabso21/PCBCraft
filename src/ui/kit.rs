//! Reusable immediate-mode UI kit: theme, input snapshot, text, buttons, fields,
//! tooltips and clipping. Every screen is drawn with these pieces so the look and
//! behaviour stay consistent.

use macroquad::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub panel: Color,
    pub panel2: Color,
    pub raised: Color,
    pub line: Color,
    pub text: Color,
    pub text2: Color,
    pub text3: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub hover: Color,
    pub error: Color,
    pub warn: Color,
    pub ok: Color,
    pub tip: Color,
    pub canvas: Color,
    pub grid: Color,
    pub grid_major: Color,
    pub sch_body: Color,
    pub sch_line: Color,
    pub sch_wire: Color,
    pub sch_pin: Color,
    pub sch_text: Color,
    pub sch_label: Color,
    pub sch_frame: Color,
    pub pcb_bg: Color,
    pub board: Color,
}

pub fn hex(h: u32) -> Color {
    Color::from_rgba((h >> 16 & 255) as u8, (h >> 8 & 255) as u8, (h & 255) as u8, 255)
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

impl Theme {
    pub fn dark() -> Theme {
        Theme {
            dark: true,
            bg: hex(0x121417),
            panel: hex(0x1A1D21),
            panel2: hex(0x202429),
            raised: hex(0x2A2F35),
            line: hex(0x2E333A),
            text: hex(0xE6E8EB),
            text2: hex(0xA4ABB4),
            text3: hex(0x6E7681),
            // Brand green from the CADCraft logo (#188858), lifted for contrast on the dark theme.
            accent: hex(0x2EB878),
            accent_text: hex(0x08200F),
            hover: hex(0x262B31),
            error: hex(0xF0605A),
            warn: hex(0xE8B04A),
            ok: hex(0x4CC38A),
            tip: hex(0x6FA8FF),
            canvas: hex(0x15181C),
            grid: hex(0x23282E),
            grid_major: hex(0x2C323A),
            sch_body: hex(0x1E2A2F),
            sch_line: hex(0xC9D1D9),
            sch_wire: hex(0x3FD0A8),
            sch_pin: hex(0x8A96A3),
            sch_text: hex(0xD7DDE4),
            sch_label: hex(0xF2C14E),
            sch_frame: hex(0x30363E),
            pcb_bg: hex(0x0E1013),
            board: hex(0x10231B),
        }
    }
    pub fn light() -> Theme {
        Theme {
            dark: false,
            bg: hex(0xEEF0F2),
            panel: hex(0xFAFBFC),
            panel2: hex(0xF2F4F6),
            raised: hex(0xFFFFFF),
            line: hex(0xDDE1E6),
            text: hex(0x1C2126),
            text2: hex(0x56606B),
            text3: hex(0x8C96A1),
            accent: hex(0x188858),
            accent_text: hex(0xFFFFFF),
            hover: hex(0xE8ECEF),
            error: hex(0xD93A35),
            warn: hex(0xC4860F),
            ok: hex(0x1F9D5C),
            tip: hex(0x2F6FDB),
            canvas: hex(0xFDFDFB),
            grid: hex(0xE7E9EC),
            grid_major: hex(0xD6DAE0),
            sch_body: hex(0xFFF7E0),
            sch_line: hex(0x8A2B2B),
            sch_wire: hex(0x13805F),
            sch_pin: hex(0x6B4A3A),
            sch_text: hex(0x26313B),
            sch_label: hex(0x2C5BC9),
            sch_frame: hex(0xC9CED4),
            pcb_bg: hex(0x1A1D20),
            board: hex(0x10231B),
        }
    }
}

#[derive(Clone, Default)]
pub struct Input {
    pub mouse: Vec2,
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub released: [bool; 3],
    pub double: bool,
    pub wheel: f32,
    pub keys: Vec<KeyCode>,
    pub keys_down: Vec<KeyCode>,
    pub chars: Vec<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub dt: f32,
    pub time: f64,
}

impl Input {
    pub fn gather(last_click: &mut (f64, Vec2)) -> Input {
        let mut i = Input::default();
        let (x, y) = mouse_position();
        i.mouse = vec2(x, y);
        let btns = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];
        for k in 0..3 {
            i.down[k] = is_mouse_button_down(btns[k]);
            i.pressed[k] = is_mouse_button_pressed(btns[k]);
            i.released[k] = is_mouse_button_released(btns[k]);
        }
        i.time = get_time();
        if i.pressed[0] {
            if i.time - last_click.0 < 0.35 && (i.mouse - last_click.1).length() < 5.0 {
                i.double = true;
                last_click.0 = 0.0;
            } else {
                *last_click = (i.time, i.mouse);
            }
        }
        i.wheel = mouse_wheel().1;
        i.keys = get_keys_pressed().into_iter().collect();
        i.keys_down = get_keys_down().into_iter().collect();
        while let Some(c) = get_char_pressed() {
            if !c.is_control() {
                i.chars.push(c);
            }
        }
        i.ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        i.shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        i.alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
        i.dt = get_frame_time().min(0.1);
        i
    }
    pub fn key(&self, k: KeyCode) -> bool {
        self.keys.contains(&k)
    }
}

pub struct Fonts {
    pub ui: Option<Font>,
    pub bold: Option<Font>,
    pub mono: Option<Font>,
    /// The CADCraft logo (the person's own artwork, see CREDITS.md).
    pub logo: Option<Texture2D>,
}

impl Ui {
    /// Draw the app logo centred at `c`, `size` pixels square.
    pub fn logo(&self, c: Vec2, size: f32) {
        if let Some(tex) = &self.fonts.logo {
            draw_texture_ex(tex, (c.x - size / 2.0).round(), (c.y - size / 2.0).round(), WHITE, DrawTextureParams { dest_size: Some(vec2(size, size)), ..Default::default() });
        } else {
            draw_poly(c.x, c.y, 6, size * 0.45, 30.0, self.t.accent);
        }
    }
}

pub struct Ui {
    pub t: Theme,
    pub fonts: Fonts,
    pub inp: Input,
    /// Rectangles of overlays drawn last frame: they block widgets underneath.
    pub overlays_prev: Vec<Rect>,
    pub overlays: Vec<Rect>,
    pub layer: u8,
    pub focus: Option<String>,
    pub focus_next: Option<String>,
    pub caret: usize,
    pub hot: Option<String>,
    pub tip: Option<(String, String, String)>,
    tip_key: String,
    tip_since: f64,
    pub anchors: HashMap<String, Rect>,
    pub drawn: HashMap<&'static str, bool>,
    pub cursor_hand: bool,
    pub clip_stack: Vec<Rect>,
    pub drag_id: Option<String>,
    pub scroll: HashMap<String, f32>,
}

impl Ui {
    pub fn new(t: Theme, fonts: Fonts) -> Ui {
        Ui {
            t,
            fonts,
            inp: Input::default(),
            overlays_prev: vec![],
            overlays: vec![],
            layer: 0,
            focus: None,
            focus_next: None,
            caret: 0,
            hot: None,
            tip: None,
            tip_key: String::new(),
            tip_since: 0.0,
            anchors: HashMap::new(),
            drawn: HashMap::new(),
            cursor_hand: false,
            clip_stack: vec![],
            drag_id: None,
            scroll: HashMap::new(),
        }
    }

    pub fn begin(&mut self, inp: Input) {
        self.inp = inp;
        self.overlays_prev = std::mem::take(&mut self.overlays);
        self.tip = None;
        self.cursor_hand = false;
        self.drawn.clear();
        if let Some(f) = self.focus_next.take() {
            self.focus = Some(f);
        }
        if self.inp.released[0] {
            self.drag_id = None;
        }
    }

    /// Whether the mouse is free to interact at the current layer.
    pub fn free(&self) -> bool {
        if self.layer == 0 {
            !self.overlays_prev.iter().any(|r| r.contains(self.inp.mouse))
        } else {
            true
        }
    }

    pub fn hover(&self, r: Rect) -> bool {
        self.free() && r.contains(self.inp.mouse) && self.clip_stack.last().map(|c| c.contains(self.inp.mouse)).unwrap_or(true)
    }

    pub fn clicked(&self, r: Rect) -> bool {
        self.hover(r) && self.inp.pressed[0]
    }

    pub fn overlay(&mut self, r: Rect) {
        self.overlays.push(r);
    }

    pub fn anchor(&mut self, name: &str, r: Rect) {
        self.anchors.insert(name.to_string(), r);
    }

    pub fn typing(&self) -> bool {
        self.focus.is_some()
    }

    // ------------------------------------------------------------ text

    pub fn font(&self, bold: bool) -> Option<&Font> {
        if bold {
            self.fonts.bold.as_ref().or(self.fonts.ui.as_ref())
        } else {
            self.fonts.ui.as_ref()
        }
    }

    pub fn text_w(&self, s: &str, size: f32) -> f32 {
        measure_text(s, self.font(false), size as u16, 1.0).width
    }
    /// Shortens `s` from the front with "…" so it fits in `w` (keeps the end of a path visible).
    pub fn ellipsize(&self, s: &str, size: f32, w: f32) -> String {
        if self.text_w(s, size) <= w {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        for k in 1..chars.len() {
            let t: String = std::iter::once('…').chain(chars[k..].iter().copied()).collect();
            if self.text_w(&t, size) <= w {
                return t;
            }
        }
        "…".into()
    }
    pub fn text_wm(&self, s: &str, size: f32) -> f32 {
        measure_text(s, self.fonts.mono.as_ref().or(self.font(false)), size as u16, 1.0).width
    }
    pub fn text_wb(&self, s: &str, size: f32) -> f32 {
        measure_text(s, self.font(true), size as u16, 1.0).width
    }

    /// Draw text with its vertical centre at y.
    pub fn text(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(s, x.round(), (y + size * 0.36).round(), TextParams { font: self.font(false), font_size: size as u16, color: c, ..Default::default() });
    }
    pub fn text_b(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(s, x.round(), (y + size * 0.36).round(), TextParams { font: self.font(true), font_size: size as u16, color: c, ..Default::default() });
    }
    pub fn text_mono(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(s, x.round(), (y + size * 0.36).round(), TextParams { font: self.fonts.mono.as_ref().or(self.font(false)), font_size: size as u16, color: c, ..Default::default() });
    }
    pub fn text_c(&self, s: &str, cx: f32, y: f32, size: f32, c: Color) {
        let w = self.text_w(s, size);
        self.text(s, cx - w / 2.0, y, size, c);
    }
    pub fn text_r(&self, s: &str, rx: f32, y: f32, size: f32, c: Color) {
        let w = self.text_w(s, size);
        self.text(s, rx - w, y, size, c);
    }
    /// Text that may be rotated (for canvas annotations).
    pub fn text_rot(&self, s: &str, x: f32, y: f32, size: f32, c: Color, rot: f32) {
        draw_text_ex(s, x, y, TextParams { font: self.font(false), font_size: size.max(1.0) as u16, color: c, rotation: rot, ..Default::default() });
    }

    /// Wrap text into lines fitting width w.
    pub fn wrap(&self, s: &str, w: f32, size: f32) -> Vec<String> {
        let mut lines = vec![];
        for para in s.split('\n') {
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let cand = if cur.is_empty() { word.to_string() } else { format!("{} {}", cur, word) };
                if self.text_w(&cand, size) > w && !cur.is_empty() {
                    lines.push(cur);
                    cur = word.to_string();
                } else {
                    cur = cand;
                }
            }
            lines.push(cur);
        }
        lines
    }

    /// Draw wrapped text; returns height used.
    pub fn para(&self, s: &str, x: f32, y: f32, w: f32, size: f32, c: Color) -> f32 {
        let lh = size * 1.4;
        let lines = self.wrap(s, w, size);
        for (i, l) in lines.iter().enumerate() {
            self.text(l, x, y + lh * 0.5 + i as f32 * lh, size, c);
        }
        lines.len() as f32 * lh
    }

    // ------------------------------------------------------------ shapes

    pub fn rect(&self, r: Rect, c: Color) {
        draw_rectangle(r.x, r.y, r.w, r.h, c);
    }
    pub fn rrect(&self, r: Rect, rad: f32, c: Color) {
        let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        if rad < 0.5 {
            return self.rect(r, c);
        }
        // Non-overlapping pieces so translucent fills stay even.
        draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, c);
        draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, c);
        draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, c);
        let n = 6;
        for (cx, cy, a0) in [(r.x + rad, r.y + rad, 180.0f32), (r.x + r.w - rad, r.y + rad, 270.0), (r.x + r.w - rad, r.y + r.h - rad, 0.0), (r.x + rad, r.y + r.h - rad, 90.0)] {
            let c0 = vec2(cx, cy);
            for k in 0..n {
                let t0 = (a0 + 90.0 * k as f32 / n as f32).to_radians();
                let t1 = (a0 + 90.0 * (k + 1) as f32 / n as f32).to_radians();
                draw_triangle(c0, c0 + vec2(t0.cos(), t0.sin()) * rad, c0 + vec2(t1.cos(), t1.sin()) * rad, c);
            }
        }
    }
    pub fn rrect_line(&self, r: Rect, rad: f32, th: f32, c: Color) {
        let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
        draw_line(r.x + rad, r.y, r.x + r.w - rad, r.y, th, c);
        draw_line(r.x + rad, r.y + r.h, r.x + r.w - rad, r.y + r.h, th, c);
        draw_line(r.x, r.y + rad, r.x, r.y + r.h - rad, th, c);
        draw_line(r.x + r.w, r.y + rad, r.x + r.w, r.y + r.h - rad, th, c);
        if rad > 0.5 {
            draw_arc(r.x + rad, r.y + rad, 12, rad, 180.0, th, 90.0, c);
            draw_arc(r.x + r.w - rad, r.y + rad, 12, rad, 270.0, th, 90.0, c);
            draw_arc(r.x + r.w - rad, r.y + r.h - rad, 12, rad, 0.0, th, 90.0, c);
            draw_arc(r.x + rad, r.y + r.h - rad, 12, rad, 90.0, th, 90.0, c);
        }
    }
    pub fn hline(&self, x0: f32, x1: f32, y: f32, c: Color) {
        draw_line(x0, y.floor() + 0.5, x1, y.floor() + 0.5, 1.0, c);
    }
    pub fn vline(&self, x: f32, y0: f32, y1: f32, c: Color) {
        draw_line(x.floor() + 0.5, y0, x.floor() + 0.5, y1, 1.0, c);
    }

    pub fn clip(&mut self, r: Rect) {
        let r = if let Some(p) = self.clip_stack.last() { intersect(*p, r) } else { r };
        self.clip_stack.push(r);
        apply_clip(Some(r));
    }
    pub fn unclip(&mut self) {
        self.clip_stack.pop();
        apply_clip(self.clip_stack.last().copied());
    }

    // ------------------------------------------------------------ widgets

    pub fn tooltip(&mut self, key: &str, title: &str, body: &str, shortcut: &str) {
        if self.tip_key != key {
            self.tip_key = key.to_string();
            self.tip_since = self.inp.time;
        }
        if self.inp.time - self.tip_since > 0.45 {
            self.tip = Some((title.to_string(), body.to_string(), shortcut.to_string()));
        }
    }

    pub fn button(&mut self, id: &str, r: Rect, label: &str, primary: bool) -> bool {
        let h = self.hover(r);
        let t = self.t;
        let bg = if primary { if h { mix(t.accent, WHITE, 0.12) } else { t.accent } } else if h { t.hover } else { t.panel2 };
        self.rrect(r, 5.0, bg);
        if !primary {
            self.rrect_line(r, 5.0, 1.0, t.line);
        }
        let fg = if primary { t.accent_text } else { t.text };
        if primary {
            let w = self.text_wb(label, 14.0);
            self.text_b(label, r.x + (r.w - w) / 2.0, r.y + r.h / 2.0, 14.0, fg);
        } else {
            self.text_c(label, r.x + r.w / 2.0, r.y + r.h / 2.0, 14.0, fg);
        }
        if h {
            self.cursor_hand = true;
        }
        let _ = id;
        self.clicked(r)
    }

    pub fn ghost_button(&mut self, r: Rect, label: &str, color: Color) -> bool {
        let h = self.hover(r);
        if h {
            self.rrect(r, 4.0, self.t.hover);
            self.cursor_hand = true;
        }
        self.text_c(label, r.x + r.w / 2.0, r.y + r.h / 2.0, 13.0, color);
        self.clicked(r)
    }

    /// Toolbar icon button with a tooltip.
    pub fn icon_button(&mut self, r: Rect, icon: super::icons::Icon, active: bool, title: &str, body: &str, key: &str) -> bool {
        let h = self.hover(r);
        let t = self.t;
        if active {
            self.rrect(r, 6.0, alpha(t.accent, 0.18));
        } else if h {
            self.rrect(r, 6.0, t.hover);
        }
        let c = if active { t.accent } else if h { t.text } else { t.text2 };
        super::icons::draw(icon, vec2(r.x + r.w / 2.0, r.y + r.h / 2.0), r.w.min(r.h) * 0.5, c);
        if h {
            self.cursor_hand = true;
            self.tooltip(title, title, body, key);
        }
        self.clicked(r)
    }

    pub fn checkbox(&mut self, r: Rect, label: &str, v: &mut bool) -> bool {
        let h = self.hover(r);
        let t = self.t;
        let b = Rect::new(r.x, r.y + r.h / 2.0 - 8.0, 16.0, 16.0);
        if *v {
            self.rrect(b, 4.0, t.accent);
            draw_line(b.x + 4.0, b.y + 8.5, b.x + 7.0, b.y + 11.5, 2.0, t.accent_text);
            draw_line(b.x + 7.0, b.y + 11.5, b.x + 12.5, b.y + 5.0, 2.0, t.accent_text);
        } else {
            self.rrect(b, 4.0, t.panel2);
            self.rrect_line(b, 4.0, 1.0, if h { t.text3 } else { t.line });
        }
        self.text(label, r.x + 24.0, r.y + r.h / 2.0, 13.0, t.text);
        if self.clicked(r) {
            *v = !*v;
            return true;
        }
        false
    }

    pub fn toggle(&mut self, r: Rect, on: bool) -> bool {
        let h = self.hover(r);
        let t = self.t;
        let tr = Rect::new(r.x, r.y + r.h / 2.0 - 9.0, 32.0, 18.0);
        self.rrect(tr, 9.0, if on { t.accent } else if h { t.raised } else { t.line });
        let kx = if on { tr.x + tr.w - 9.0 } else { tr.x + 9.0 };
        draw_circle(kx, tr.y + 9.0, 7.0, if on { t.accent_text } else { t.text2 });
        if h {
            self.cursor_hand = true;
        }
        self.clicked(r)
    }

    /// Segmented control; returns the newly picked index.
    pub fn segmented(&mut self, r: Rect, items: &[&str], sel: usize) -> Option<usize> {
        let t = self.t;
        self.rrect(r, 6.0, t.panel2);
        self.rrect_line(r, 6.0, 1.0, t.line);
        let w = r.w / items.len() as f32;
        let mut out = None;
        for (i, it) in items.iter().enumerate() {
            let cell = Rect::new(r.x + i as f32 * w + 2.0, r.y + 2.0, w - 4.0, r.h - 4.0);
            let h = self.hover(cell);
            if i == sel {
                self.rrect(cell, 5.0, t.raised);
            } else if h {
                self.rrect(cell, 5.0, t.hover);
            }
            self.text_c(it, cell.x + cell.w / 2.0, cell.y + cell.h / 2.0, 13.0, if i == sel { t.text } else { t.text2 });
            if self.clicked(cell) && i != sel {
                out = Some(i);
            }
        }
        out
    }

    /// Single-line text field. Returns (changed, submitted).
    pub fn field(&mut self, id: &str, r: Rect, v: &mut String, placeholder: &str) -> (bool, bool) {
        let t = self.t;
        let focused = self.focus.as_deref() == Some(id);
        let h = self.hover(r);
        self.rrect(r, 5.0, if focused { t.raised } else { t.panel2 });
        self.rrect_line(r, 5.0, 1.0, if focused { t.accent } else if h { t.text3 } else { t.line });
        let mut changed = false;
        let mut submitted = false;
        if self.clicked(r) && !focused {
            self.focus = Some(id.to_string());
            self.caret = v.chars().count();
        } else if self.inp.pressed[0] && focused && !self.hover(r) {
            self.focus = None;
            submitted = true;
        }
        let focused = self.focus.as_deref() == Some(id);
        if focused {
            let n = v.chars().count();
            self.caret = self.caret.min(n);
            for c in self.inp.chars.clone() {
                let bi = byte_idx(v, self.caret);
                v.insert(bi, c);
                self.caret += 1;
                changed = true;
            }
            for k in self.inp.keys.clone() {
                match k {
                    KeyCode::Backspace if self.caret > 0 => {
                        let bi = byte_idx(v, self.caret - 1);
                        v.remove(bi);
                        self.caret -= 1;
                        changed = true;
                    }
                    KeyCode::Delete if self.caret < v.chars().count() => {
                        let bi = byte_idx(v, self.caret);
                        v.remove(bi);
                        changed = true;
                    }
                    KeyCode::Left => self.caret = self.caret.saturating_sub(1),
                    KeyCode::Right => self.caret = (self.caret + 1).min(v.chars().count()),
                    KeyCode::Home => self.caret = 0,
                    KeyCode::End => self.caret = v.chars().count(),
                    KeyCode::Enter | KeyCode::KpEnter => {
                        submitted = true;
                        self.focus = None;
                    }
                    KeyCode::Escape | KeyCode::Tab => {
                        self.focus = None;
                        submitted = k == KeyCode::Tab;
                    }
                    _ => {}
                }
            }
            if self.inp.ctrl && self.inp.key(KeyCode::A) {
                self.caret = v.chars().count();
            }
        }
        self.clip(Rect::new(r.x + 2.0, r.y, r.w - 4.0, r.h));
        if v.is_empty() && !focused {
            self.text(placeholder, r.x + 8.0, r.y + r.h / 2.0, 13.0, t.text3);
        } else {
            self.text(v, r.x + 8.0, r.y + r.h / 2.0, 13.0, t.text);
        }
        if self.focus.as_deref() == Some(id) && (self.inp.time * 2.0) as i64 % 2 == 0 {
            let pre: String = v.chars().take(self.caret).collect();
            let x = r.x + 8.0 + self.text_w(&pre, 13.0) + 1.0;
            draw_line(x, r.y + 6.0, x, r.y + r.h - 6.0, 1.5, t.accent);
        }
        self.unclip();
        (changed, submitted)
    }

    /// A numeric field showing `v` and writing back on submit. Returns true when changed.
    pub fn num_field(&mut self, id: &str, r: Rect, v: &mut f32, buf: &mut HashMap<String, String>) -> bool {
        let focused = self.focus.as_deref() == Some(id);
        let mut s = if focused { buf.get(id).cloned().unwrap_or_else(|| fmt_num(*v)) } else { fmt_num(*v) };
        let (_, sub) = self.field(id, r, &mut s, "");
        let now_focused = self.focus.as_deref() == Some(id);
        if now_focused {
            buf.insert(id.to_string(), s.clone());
        }
        if sub || (focused && !now_focused) {
            buf.remove(id);
            if let Ok(x) = s.trim().trim_end_matches("mm").trim().parse::<f32>() {
                if (x - *v).abs() > 1e-6 {
                    *v = x;
                    return true;
                }
            }
        }
        false
    }

    pub fn section(&self, x: f32, y: f32, w: f32, title: &str) {
        self.text_b(&title.to_uppercase(), x, y, 11.0, self.t.text3);
        let _ = w;
    }

    pub fn badge(&self, x: f32, y: f32, s: &str, c: Color) -> f32 {
        let w = self.text_w(s, 11.0) + 10.0;
        self.rrect(Rect::new(x, y - 8.0, w, 16.0), 8.0, alpha(c, 0.18));
        self.text(s, x + 5.0, y, 11.0, c);
        w
    }

    pub fn scroll_area(&mut self, id: &str, r: Rect, content_h: f32) -> f32 {
        let mut off = *self.scroll.get(id).unwrap_or(&0.0);
        if self.hover(r) && self.inp.wheel != 0.0 {
            off -= self.inp.wheel.signum() * 48.0;
        }
        let max = (content_h - r.h).max(0.0);
        off = off.clamp(0.0, max);
        self.scroll.insert(id.to_string(), off);
        if max > 0.0 {
            let bh = (r.h * r.h / content_h).max(24.0);
            let by = r.y + (r.h - bh) * off / max;
            self.rrect(Rect::new(r.x + r.w - 5.0, by, 3.0, bh), 1.5, alpha(self.t.text3, 0.5));
        }
        off
    }

    pub fn draw_tooltip(&self) {
        let Some((title, body, key)) = &self.tip else { return };
        let t = self.t;
        let w = 260.0f32;
        let lines = if body.is_empty() || body == title { vec![] } else { self.wrap(body, w - 20.0, 12.5) };
        let h = 30.0 + lines.len() as f32 * 17.0 + if lines.is_empty() { 0.0 } else { 4.0 };
        let mut x = self.inp.mouse.x + 14.0;
        let mut y = self.inp.mouse.y + 18.0;
        if x + w > screen_width() - 4.0 {
            x = screen_width() - w - 4.0;
        }
        if y + h > screen_height() - 4.0 {
            y = self.inp.mouse.y - h - 8.0;
        }
        let r = Rect::new(x, y, w, h);
        self.rrect(Rect::new(r.x + 1.0, r.y + 2.0, r.w, r.h), 6.0, Color::new(0.0, 0.0, 0.0, 0.25));
        self.rrect(r, 6.0, if t.dark { hex(0x2B3138) } else { hex(0x22282E) });
        let fg = hex(0xF1F3F5);
        self.text_b(title, x + 10.0, y + 15.0, 13.0, fg);
        if !key.is_empty() {
            let kw = self.text_w(key, 11.0) + 10.0;
            self.rrect(Rect::new(x + w - kw - 8.0, y + 7.0, kw, 17.0), 4.0, hex(0x3A424B));
            self.text(key, x + w - kw - 3.0, y + 15.5, 11.0, hex(0xC9D1D9));
        }
        for (i, l) in lines.iter().enumerate() {
            self.text(l, x + 10.0, y + 36.0 + i as f32 * 17.0, 12.5, hex(0xB7C0CA));
        }
    }
}

pub fn fmt_num(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s
    }
}

fn byte_idx(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(i, _)| i).unwrap_or(s.len())
}

pub fn intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

pub fn apply_clip(r: Option<Rect>) {
    unsafe {
        let gl = get_internal_gl().quad_gl;
        gl.scissor(r.map(|r| (r.x as i32, r.y as i32, r.w.max(0.0) as i32, r.h.max(0.0) as i32)));
    }
}

/// Thick line with round caps.
pub fn seg(a: Vec2, b: Vec2, w: f32, c: Color) {
    draw_line(a.x, a.y, b.x, b.y, w, c);
    if w > 2.5 {
        draw_circle(a.x, a.y, w / 2.0, c);
        draw_circle(b.x, b.y, w / 2.0, c);
    }
}

pub fn dashed(a: Vec2, b: Vec2, w: f32, dash: f32, c: Color) {
    let d = b - a;
    let l = d.length();
    if l < 0.5 {
        return;
    }
    let n = (l / dash).ceil() as i32;
    for i in (0..n).step_by(2) {
        let t0 = i as f32 * dash / l;
        let t1 = ((i + 1) as f32 * dash / l).min(1.0);
        draw_line(a.x + d.x * t0, a.y + d.y * t0, a.x + d.x * t1, a.y + d.y * t1, w, c);
    }
}
