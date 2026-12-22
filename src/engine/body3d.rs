//! Generated 3D bodies for footprints that have no 3D model file.
//!
//! Every shape is built from the footprint itself: its pads (where the leads land), its
//! name (package codes such as 0603, SOT-23, CP_Elec_6.3x7.7, QFN-24_4x4mm, XAL6060) and
//! the designator. Coordinates are the footprint's own frame: x/y as on the board (mm),
//! z up from the board surface. Body sizes come from the package standards named in the
//! footprint (JEDEC / EIA outlines); heights that a name does not give are typical values
//! for the family (listed in MECHANICS.md, marked estimated).

use super::model::*;
use macroquad::math::{vec2, vec3, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug)]
pub struct V3 {
    pub p: Vec3,
    pub n: Vec3,
    pub c: [u8; 3],
    /// Material code: roughness (0..1), plus 2 for metals.
    pub m: f32,
}

#[derive(Default, Clone, Debug)]
pub struct Mesh3 {
    pub v: Vec<V3>,
    pub i: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Mat {
    pub c: [u8; 3],
    pub m: f32,
}

const fn mat(c: [u8; 3], metal: bool, rough: f32) -> Mat {
    Mat { c, m: if metal { 2.0 + rough } else { rough } }
}

pub const BLACK_PLASTIC: Mat = mat([30, 30, 32], false, 0.5);
pub const MATTE_BLACK: Mat = mat([36, 36, 38], false, 0.9);
pub const DOT: Mat = mat([62, 62, 66], false, 0.22);
pub const TIN: Mat = mat([206, 208, 212], true, 0.32);
pub const GOLD: Mat = mat([236, 192, 98], true, 0.28);
pub const ALU: Mat = mat([216, 218, 220], true, 0.4);
pub const ALU_TOP: Mat = mat([226, 227, 229], true, 0.5);
pub const CERAMIC: Mat = mat([132, 94, 66], false, 0.62);
pub const RES_BODY: Mat = mat([40, 40, 42], false, 0.55);
pub const WHITE_PLASTIC: Mat = mat([238, 238, 232], false, 0.45);
pub const BEIGE: Mat = mat([228, 222, 198], false, 0.62);
pub const YELLOW_NYLON: Mat = mat([228, 190, 52], false, 0.5);
pub const TERMINAL_GREEN: Mat = mat([44, 140, 84], false, 0.5);
pub const SLEEVE: Mat = mat([30, 30, 34], false, 0.45);
pub const SLEEVE_BLUE: Mat = mat([34, 44, 92], false, 0.4);
pub const STRIPE: Mat = mat([176, 178, 184], false, 0.45);
pub const TANTALUM: Mat = mat([222, 168, 44], false, 0.5);
pub const TANT_BAND: Mat = mat([150, 98, 24], false, 0.5);
pub const BAND: Mat = mat([196, 196, 196], false, 0.5);
pub const OPENING: Mat = mat([16, 16, 18], false, 0.9);
pub const LID: Mat = mat([210, 212, 216], true, 0.3);
pub const BASE_CERAMIC: Mat = mat([214, 196, 160], false, 0.7);
pub const RES_AXIAL: Mat = mat([216, 192, 150], false, 0.55);
pub const BGA_SUB: Mat = mat([62, 72, 44], false, 0.5);

impl Mesh3 {
    fn put(&mut self, p: Vec3, n: Vec3, m: Mat) -> u32 {
        self.v.push(V3 { p, n, c: m.c, m: m.m });
        (self.v.len() - 1) as u32
    }
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, m: Mat) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let i = self.put(a, n, m);
        self.put(b, n, m);
        self.put(c, n, m);
        self.i.extend_from_slice(&[i, i + 1, i + 2]);
    }
    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, m: Mat) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let n = if n == Vec3::ZERO { (c - a).cross(d - a).normalize_or_zero() } else { n };
        let i = self.put(a, n, m);
        self.put(b, n, m);
        self.put(c, n, m);
        self.put(d, n, m);
        self.i.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// A quad with its own vertex normals (smooth shading).
    fn quad_n(&mut self, p: [Vec3; 4], n: [Vec3; 4], m: Mat) {
        let i = self.put(p[0], n[0], m);
        self.put(p[1], n[1], m);
        self.put(p[2], n[2], m);
        self.put(p[3], n[3], m);
        self.i.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// Flat convex polygon facing up (or down).
    pub fn flat(&mut self, poly: &[Vec2], z: f32, up: bool, m: Mat) {
        if poly.len() < 3 {
            return;
        }
        let n = vec3(0.0, 0.0, if up { 1.0 } else { -1.0 });
        let i0 = self.v.len() as u32;
        for p in poly {
            self.put(vec3(p.x, p.y, z), n, m);
        }
        for k in 1..poly.len() as u32 - 1 {
            self.i.extend_from_slice(&[i0, i0 + k, i0 + k + 1]);
        }
    }
    pub fn rect_top(&mut self, c: Vec2, h: Vec2, z: f32, m: Mat) {
        self.flat(&[c + vec2(-h.x, -h.y), c + vec2(h.x, -h.y), c + vec2(h.x, h.y), c + vec2(-h.x, h.y)], z, true, m);
    }
    pub fn disc(&mut self, c: Vec2, r: f32, z: f32, m: Mat) {
        let n = seg_for(r);
        let poly: Vec<Vec2> = (0..n).map(|k| c + Vec2::from_angle(k as f32 / n as f32 * TAU) * r).collect();
        self.flat(&poly, z, true, m);
    }
    /// Straight-sided prism of a convex outline from z0 to z1 with a flat top.
    pub fn prism(&mut self, poly: &[Vec2], z0: f32, z1: f32, m: Mat) {
        for k in 0..poly.len() {
            let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
            self.quad(vec3(a.x, a.y, z0), vec3(b.x, b.y, z0), vec3(b.x, b.y, z1), vec3(a.x, a.y, z1), m);
        }
        self.flat(poly, z1, true, m);
    }
    /// Extrude an outline (given as a function of how far it is inset) from z0 to z1 with a
    /// rounded top edge of radius `b`. `mat` picks the material of each wall facet from its
    /// outward normal; `top` adds a flat top.
    fn extrude(&mut self, ring: &dyn Fn(f32) -> Vec<(Vec2, Vec2)>, z0: f32, z1: f32, b: f32, mat: &dyn Fn(Vec2) -> Mat, top: Option<Mat>) {
        let b = b.max(0.0).min((z1 - z0) * 0.5);
        // (inset, z, normal xy scale, normal z)
        let mut rows: Vec<(f32, f32, f32, f32)> = vec![(0.0, z0, 1.0, 0.0), (0.0, z1 - b, 1.0, 0.0)];
        if b > 1e-4 {
            for s in 1..=3 {
                let t = s as f32 / 3.0 * FRAC_PI_2;
                rows.push((b * (1.0 - t.cos()), z1 - b + b * t.sin(), t.cos(), t.sin()));
            }
        }
        let rings: Vec<Vec<(Vec2, Vec2)>> = rows.iter().map(|r| ring(r.0)).collect();
        let n = rings[0].len();
        for w in 0..rows.len() - 1 {
            let (ra, rb) = (&rings[w], &rings[w + 1]);
            let (sa, sb) = (rows[w], rows[w + 1]);
            for k in 0..n {
                let k2 = (k + 1) % n;
                if (ra[k].0 - ra[k2].0).length_squared() < 1e-10 && (rb[k].0 - rb[k2].0).length_squared() < 1e-10 {
                    continue;
                }
                let mid = (ra[k].1 + ra[k2].1).normalize_or_zero();
                let m = mat(mid);
                let p = |r: &Vec<(Vec2, Vec2)>, i: usize, z: f32| vec3(r[i].0.x, r[i].0.y, z);
                let nn = |r: &Vec<(Vec2, Vec2)>, i: usize, s: (f32, f32, f32, f32)| vec3(r[i].1.x * s.2, r[i].1.y * s.2, s.3).normalize_or_zero();
                self.quad_n([p(ra, k, sa.1), p(ra, k2, sa.1), p(rb, k2, sb.1), p(rb, k, sb.1)], [nn(ra, k, sa), nn(ra, k2, sa), nn(rb, k2, sb), nn(rb, k, sb)], m);
            }
        }
        if let Some(m) = top {
            let last = rings.last().unwrap();
            let poly: Vec<Vec2> = last.iter().map(|x| x.0).collect();
            self.flat(&poly, z1, true, m);
        }
    }
    /// Rounded box: corner radius `r` on the vertical edges, rounded top edge `b`.
    pub fn rbox(&mut self, c: Vec2, h: Vec2, z0: f32, z1: f32, r: f32, b: f32, m: Mat) {
        self.rbox_ex(c, h, z0, z1, r, b, &|_| m, Some(m));
    }
    pub fn rbox_ex(&mut self, c: Vec2, h: Vec2, z0: f32, z1: f32, r: f32, b: f32, mat: &dyn Fn(Vec2) -> Mat, top: Option<Mat>) {
        let h = vec2(h.x.max(0.01), h.y.max(0.01));
        let r = r.clamp(0.0, h.x.min(h.y));
        let b = b.clamp(0.0, h.x.min(h.y) * 0.9);
        let seg = if r > 0.6 { 6 } else { 3 };
        let ring = move |d: f32| -> Vec<(Vec2, Vec2)> {
            let cr = r.max(d);
            let rr = (r - d).max(0.0);
            let mut out = Vec::with_capacity(4 * (seg + 1));
            for (k, (sx, sy)) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].iter().enumerate() {
                let cc = c + vec2(sx * (h.x - cr), sy * (h.y - cr));
                for s in 0..=seg {
                    let a = (k as f32 + s as f32 / seg as f32) * FRAC_PI_2;
                    let n = Vec2::from_angle(a);
                    out.push((cc + n * rr, n));
                }
            }
            out
        };
        self.extrude(&ring, z0, z1, b, mat, top);
    }
    /// Upright cylinder with a rounded top edge.
    pub fn cyl(&mut self, c: Vec2, r: f32, z0: f32, z1: f32, b: f32, mat: &dyn Fn(Vec2) -> Mat, top: Option<Mat>) {
        let n = seg_for(r);
        let ring = move |d: f32| -> Vec<(Vec2, Vec2)> {
            (0..n)
                .map(|k| {
                    let a = Vec2::from_angle(k as f32 / n as f32 * TAU);
                    (c + a * (r - d), a)
                })
                .collect()
        };
        self.extrude(&ring, z0, z1, b, mat, top);
    }
    /// A bar with a rectangular cross-section (w wide, t thick) from a to b.
    pub fn beam(&mut self, a: Vec3, b: Vec3, w: f32, t: f32, m: Mat) {
        let d = (b - a).normalize_or_zero();
        if d == Vec3::ZERO {
            return;
        }
        let hint = if d.z.abs() > 0.9 { Vec3::X } else { Vec3::Z };
        let side = d.cross(hint).normalize() * (w / 2.0);
        let up = side.normalize().cross(d).normalize() * (t / 2.0);
        let c = |p: Vec3, s: f32, u: f32| p + side * s + up * u;
        let (a1, a2, a3, a4) = (c(a, -1.0, -1.0), c(a, 1.0, -1.0), c(a, 1.0, 1.0), c(a, -1.0, 1.0));
        let (b1, b2, b3, b4) = (c(b, -1.0, -1.0), c(b, 1.0, -1.0), c(b, 1.0, 1.0), c(b, -1.0, 1.0));
        self.quad(a4, a3, b3, b4, m);
        self.quad(a1, b1, b2, a2, m);
        self.quad(a2, b2, b3, a3, m);
        self.quad(a1, a4, b4, b1, m);
        self.quad(a1, a2, a3, a4, m);
        self.quad(b1, b4, b3, b2, m);
    }
    /// Cylinder along any axis (leads, axial bodies, bands).
    pub fn tube(&mut self, a: Vec3, b: Vec3, r: f32, caps: bool, m: Mat) {
        let d = (b - a).normalize_or_zero();
        if d == Vec3::ZERO {
            return;
        }
        let hint = if d.z.abs() > 0.9 { Vec3::X } else { Vec3::Z };
        let u = d.cross(hint).normalize();
        let v = d.cross(u).normalize();
        let n = seg_for(r);
        for k in 0..n {
            let a0 = k as f32 / n as f32 * TAU;
            let a1 = (k + 1) as f32 / n as f32 * TAU;
            let n0 = u * a0.cos() + v * a0.sin();
            let n1 = u * a1.cos() + v * a1.sin();
            self.quad_n([a + n0 * r, b + n0 * r, b + n1 * r, a + n1 * r], [n0, n0, n1, n1], m);
            if caps {
                self.tri(b, b + n1 * r, b + n0 * r, m);
                self.tri(a, a + n0 * r, a + n1 * r, m);
            }
        }
    }
    /// Half sphere (LED domes).
    pub fn dome(&mut self, c: Vec3, r: f32, m: Mat) {
        let n = seg_for(r);
        let rows = 6;
        for j in 0..rows {
            let t0 = j as f32 / rows as f32 * FRAC_PI_2;
            let t1 = (j + 1) as f32 / rows as f32 * FRAC_PI_2;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * TAU;
                let a1 = (k + 1) as f32 / n as f32 * TAU;
                let s = |t: f32, a: f32| vec3(t.cos() * a.cos(), t.cos() * a.sin(), t.sin());
                let (p0, p1, p2, p3) = (s(t0, a0), s(t0, a1), s(t1, a1), s(t1, a0));
                self.quad_n([c + p0 * r, c + p1 * r, c + p2 * r, c + p3 * r], [p0, p1, p2, p3], m);
            }
        }
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.v {
            lo = lo.min(v.p);
            hi = hi.max(v.p);
        }
        (lo, hi)
    }
    /// Darken what sits close to the board, so parts look seated (baked ambient occlusion).
    fn bake_ao(&mut self) {
        for v in self.v.iter_mut() {
            let z = v.p.z.max(0.0);
            let k = 0.6 + 0.4 * smooth(0.0, 0.7, z);
            v.c = [(v.c[0] as f32 * k) as u8, (v.c[1] as f32 * k) as u8, (v.c[2] as f32 * k) as u8];
        }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn seg_for(r: f32) -> usize {
    if r < 0.35 {
        8
    } else if r < 1.2 {
        14
    } else if r < 3.0 {
        24
    } else {
        36
    }
}

// ---------------------------------------------------------------- results

pub struct Body {
    pub mesh: Mesh3,
    /// Plain name of the package family the shape was made for ("Chip capacitor 0603").
    pub family: String,
    /// Highest point above the board (mm).
    pub height: f32,
    /// Footprint of the body on the board (local frame), for its shadow.
    pub lo: Vec2,
    pub hi: Vec2,
}

pub enum Gen {
    Body(Body),
    /// No body on purpose (test points, mounting holes, wire pads …): the reason.
    PadsOnly(&'static str),
}

/// Everything the generator needs to know about one placed footprint.
pub struct Input<'a> {
    pub fp: &'a FootprintDef,
    pub designator: &'a str,
    pub value: &'a str,
    /// Built-in library parts carry a rough model (used for heights and colours only).
    pub hint: Option<&'a Model3d>,
    pub board_thickness: f32,
}

// ---------------------------------------------------------------- name parsing

fn num_at(s: &[u8], i: usize) -> Option<(f32, usize)> {
    let mut j = i;
    let mut dot = false;
    while j < s.len() && (s[j].is_ascii_digit() || (s[j] == b'.' && !dot && j + 1 < s.len() && s[j + 1].is_ascii_digit())) {
        if s[j] == b'.' {
            dot = true;
        }
        j += 1;
    }
    if j == i {
        return None;
    }
    std::str::from_utf8(&s[i..j]).ok()?.parse().ok().map(|v| (v, j))
}

/// The number right after `tok` (first place where one follows).
fn after(n: &str, tok: &str) -> Option<f32> {
    let b = n.as_bytes();
    let mut from = 0;
    while let Some(k) = n[from..].find(tok) {
        let i = from + k + tok.len();
        if let Some((v, _)) = num_at(b, i) {
            return Some(v);
        }
        from = from + k + 1;
    }
    None
}

/// "4X4MM", "3.9X4.9MM", "6.3X7.7" after a given marker… → (a, b).
fn dims_x(n: &str, need_mm: bool) -> Option<(f32, f32)> {
    let b = n.as_bytes();
    for i in 0..b.len() {
        if i > 0 && (b[i - 1].is_ascii_digit() || b[i - 1] == b'.') {
            continue;
        }
        let Some((a, j)) = num_at(b, i) else { continue };
        if j < b.len() && b[j] == b'X' {
            if let Some((c, k)) = num_at(b, j + 1) {
                let mut k2 = k;
                if k2 < b.len() && b[k2] == b'X' {
                    if let Some((_, k3)) = num_at(b, k2 + 1) {
                        k2 = k3;
                    }
                }
                if !need_mm || n[k2..].starts_with("MM") {
                    return Some((a, c));
                }
            }
        }
    }
    None
}

/// EasyEDA / LCSC style "L4.0-W4.0[-H1.0]".
fn dims_lw(n: &str) -> Option<(f32, f32, Option<f32>)> {
    let b = n.as_bytes();
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b'L' && (i == 0 || b[i - 1] == b'_' || b[i - 1] == b'-') {
            if let Some((l, j)) = num_at(b, i + 1) {
                if n[j..].starts_with("-W") {
                    if let Some((w, k)) = num_at(b, j + 2) {
                        let h = if n[k..].starts_with("-H") { num_at(b, k + 2).map(|x| x.0) } else { None };
                        return Some((l, w, h));
                    }
                }
            }
        }
    }
    None
}

/// Chip passive size (length, width) from "1608Metric" or an imperial code (0603).
fn chip_code(n: &str) -> Option<(f32, f32, String)> {
    if let Some(k) = n.find("METRIC") {
        let b = n.as_bytes();
        if k >= 4 && b[k - 4..k].iter().all(|c| c.is_ascii_digit()) && (k == 4 || !b[k - 5].is_ascii_digit()) {
            let s = &n[k - 4..k];
            let l: f32 = s[..2].parse::<f32>().ok()? / 10.0;
            let w: f32 = s[2..].parse::<f32>().ok()? / 10.0;
            let imp = IMPERIAL.iter().find(|x| (x.1 - l).abs() < 0.15 && (x.2 - w).abs() < 0.15).map(|x| x.0.to_string()).unwrap_or_else(|| s.to_string());
            return Some((l, w, imp));
        }
    }
    for tok in n.split(|c: char| !c.is_ascii_alphanumeric()) {
        let digits = tok.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        if tok.len() - digits.len() > 2 {
            continue;
        }
        if let Some(x) = IMPERIAL.iter().find(|x| x.0 == digits) {
            return Some((x.1, x.2, x.0.to_string()));
        }
    }
    None
}

const IMPERIAL: [(&str, f32, f32); 12] = [
    ("01005", 0.4, 0.2),
    ("0201", 0.6, 0.3),
    ("0402", 1.0, 0.5),
    ("0603", 1.6, 0.8),
    ("0805", 2.0, 1.25),
    ("1008", 2.5, 2.0),
    ("1206", 3.2, 1.6),
    ("1210", 3.2, 2.5),
    ("1812", 4.5, 3.2),
    ("2010", 5.0, 2.5),
    ("2220", 5.7, 5.0),
    ("2512", 6.3, 3.2),
];

/// Power-inductor size codes like XAL6060, CKNR5040, SRP7028 → (size, height).
fn inductor_code(n: &str) -> Option<(f32, f32)> {
    let b = n.as_bytes();
    for i in 1..b.len() {
        if b[i - 1].is_ascii_alphabetic() && i + 4 <= b.len() && b[i..i + 4].iter().all(|c| c.is_ascii_digit()) && (i + 4 == b.len() || !b[i + 4].is_ascii_digit()) {
            let s = &n[i..i + 4];
            let a: f32 = s[..2].parse::<f32>().ok()? / 10.0;
            let h: f32 = s[2..].parse::<f32>().ok()? / 10.0;
            if (1.5..=15.0).contains(&a) && (0.5..=10.0).contains(&h) {
                return Some((a, h));
            }
        }
    }
    None
}

fn has(n: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| n.contains(k))
}

// ---------------------------------------------------------------- pad helpers

struct Pads<'a> {
    all: Vec<&'a PadDef>,
}

impl<'a> Pads<'a> {
    fn half(p: &PadDef) -> Vec2 {
        let s = vec2(p.size.x, p.size.y) * 0.5;
        if (p.angle.rem_euclid(180.0) - 90.0).abs() < 1.0 {
            vec2(s.y, s.x)
        } else {
            s
        }
    }
    fn pos(p: &PadDef) -> Vec2 {
        vec2(p.pos.x, p.pos.y)
    }
    fn bbox(&self) -> (Vec2, Vec2) {
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = Vec2::splat(f32::MIN);
        for p in &self.all {
            lo = lo.min(Self::pos(p) - Self::half(p));
            hi = hi.max(Self::pos(p) + Self::half(p));
        }
        (lo, hi)
    }
    fn centers(&self) -> (Vec2, Vec2) {
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = Vec2::splat(f32::MIN);
        for p in &self.all {
            lo = lo.min(Self::pos(p));
            hi = hi.max(Self::pos(p));
        }
        (lo, hi)
    }
    fn distinct(&self, x: bool) -> usize {
        let mut v: Vec<f32> = self.all.iter().map(|p| if x { p.pos.x } else { p.pos.y }).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        v.len()
    }
    fn first(&self) -> Option<&'a PadDef> {
        self.all.iter().find(|p| p.num == "1" || p.num == "A1" || p.num == "+").or(self.all.first()).copied()
    }
    fn second(&self) -> Option<&'a PadDef> {
        let f = self.first()?;
        self.all.iter().find(|p| p.num == "2" || p.num == "-").or(self.all.iter().find(|p| !std::ptr::eq(**p, f))).copied()
            .filter(|p| !std::ptr::eq(*p, f))
    }
    fn tht(&self) -> bool {
        self.all.iter().any(|p| p.drill > 0.0)
    }
}

/// Unit axis from pad 1 to pad 2 (x when unclear).
fn axis2(p: &Pads) -> (Vec2, Vec2) {
    match (p.first(), p.second()) {
        (Some(a), Some(b)) => {
            let (pa, pb) = (Pads::pos(a), Pads::pos(b));
            let d = (pb - pa).normalize_or_zero();
            ((pa + pb) * 0.5, if d == Vec2::ZERO { Vec2::X } else { d })
        }
        _ => (Vec2::ZERO, Vec2::X),
    }
}

/// Axis-aligned version of a direction (bodies are built square to the footprint).
fn snap(d: Vec2) -> Vec2 {
    if d.x.abs() >= d.y.abs() {
        vec2(d.x.signum(), 0.0)
    } else {
        vec2(0.0, d.y.signum())
    }
}

/// Half extents of a box whose `along` size lies on axis `a`.
fn hx(a: Vec2, along: f32, across: f32) -> Vec2 {
    if a.x.abs() > 0.5 {
        vec2(along / 2.0, across / 2.0)
    } else {
        vec2(across / 2.0, along / 2.0)
    }
}

fn pin1_dot(m: &mut Mesh3, c: Vec2, h: Vec2, z: f32, p1: Option<&PadDef>) {
    let Some(p1) = p1 else { return };
    let d = Pads::pos(p1) - c;
    let r = (h.x.min(h.y) * 0.13).clamp(0.12, 0.45);
    let sx = if d.x.abs() < 0.05 { -1.0 } else { d.x.signum() };
    let sy = if d.y.abs() < 0.05 { -1.0 } else { d.y.signum() };
    let p = c + vec2(sx * (h.x - 2.4 * r).max(0.0), sy * (h.y - 2.4 * r).max(0.0));
    m.disc(p, r, z + 0.004, DOT);
}

/// Through-hole leads poking out under the board.
fn tails(m: &mut Mesh3, pads: &Pads, th: f32) {
    for p in pads.all.iter().filter(|p| p.drill > 0.0) {
        let c = Pads::pos(p);
        let w = (p.drill * 0.6).clamp(0.3, 1.0);
        m.beam(vec3(c.x, c.y, 0.3), vec3(c.x, c.y, -(th + 1.2)), w, w, TIN);
    }
}

/// Gull-wing lead from the body edge out to the pad.
fn gull(m: &mut Mesh3, edge: Vec2, u: Vec2, end_t: f32, w: f32, zt: f32, t: f32) {
    if end_t < 0.2 {
        m.beam(vec3(edge.x, edge.y, t / 2.0) - vec3(u.x, u.y, 0.0) * 0.15, vec3(edge.x, edge.y, t / 2.0) + vec3(u.x, u.y, 0.0) * end_t.max(0.05), w, t, TIN);
        return;
    }
    let p = |s: f32, z: f32| vec3(edge.x + u.x * s, edge.y + u.y * s, z);
    let t1 = (end_t * 0.22).min(0.25);
    let t2 = (end_t * 0.45).min(t1 + 0.3);
    let pts = [p(-0.1, zt), p(t1, zt), p(t2, t / 2.0), p(end_t, t / 2.0)];
    for k in 0..3 {
        m.beam(pts[k], pts[k + 1], w, t, TIN);
    }
}

/// Which side of a box a pad leaves from: outward unit vector and the edge point.
fn side_of(c: Vec2, h: Vec2, p: Vec2) -> (Vec2, f32) {
    let d = p - c;
    let ox = d.x.abs() - h.x;
    let oy = d.y.abs() - h.y;
    if ox >= oy {
        (vec2(d.x.signum(), 0.0), ox)
    } else {
        (vec2(0.0, d.y.signum()), oy)
    }
}

// ---------------------------------------------------------------- families

pub fn generate(inp: &Input) -> Gen {
    let n = inp.fp.name.to_uppercase();
    let d: String = inp.designator.to_uppercase().chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let pads = Pads { all: inp.fp.pads.iter().filter(|p| !(p.num.is_empty() && p.drill > 0.0 && p.size.x <= p.drill + 1e-3)).collect() };
    if has(&n, &["MOUNTINGHOLE", "MOUNTING_HOLE"]) || (d == "H" && n.contains("HOLE")) {
        return Gen::PadsOnly("Mounting hole");
    }
    if pads.all.is_empty() {
        return Gen::PadsOnly(if inp.fp.pads.iter().any(|p| p.drill > 0.0) { "Mounting hole" } else { "No pads" });
    }
    if has(&n, &["TESTPOINT", "TEST_POINT"]) || d == "TP" {
        return Gen::PadsOnly("Test point");
    }
    if has(&n, &["FIDUCIAL"]) || d == "FID" {
        return Gen::PadsOnly("Fiducial");
    }
    if has(&n, &["SOLDERWIRE", "SOLDER_WIRE", "WIREPAD", "WIRE_PAD"]) {
        return Gen::PadsOnly("Wire solder pads");
    }
    if has(&n, &["NETTIE", "NET_TIE"]) {
        return Gen::PadsOnly("Net tie");
    }
    if has(&n, &["SOLDERJUMPER", "SOLDER_JUMPER", "JUMPER_SOLDER"]) {
        return Gen::PadsOnly("Solder jumper");
    }
    if has(&n, &["LOGO", "SYMBOL_"]) {
        return Gen::PadsOnly("Artwork");
    }
    if has(&n, &["TAG-CONNECT", "TAGCONNECT", "TC2030", "TC2050"]) {
        return Gen::PadsOnly("Cable footprint");
    }
    let smd = !pads.tht();
    let th = inp.board_thickness;
    let mut m = Mesh3::default();
    let family: String;
    let two = pads.all.len() == 2;

    if has(&n, &["CP_ELEC", "CAP_ELEC", "ELEC_", "CP_RADIAL", "RADIAL 5MM", "C_RADIAL"]) || (n.contains("RADIAL") && d.starts_with('C')) {
        family = electrolytic(&mut m, &n, &pads, smd, inp);
    } else if has(&n, &["TANTALUM", "CP_EIA"]) {
        family = tantalum(&mut m, &n, &pads);
    } else if (n.contains("LED_D") || n == "LED 3MM" || n.contains("LED_RADIAL")) && !smd {
        family = led_tht(&mut m, &n, &pads, inp);
    } else if smd && two && chip_code(&n).is_some() && !has(&n, &["SOD", "SMA", "SMB", "SMC"]) {
        family = chip(&mut m, &n, &d, &pads, inp);
    } else if smd && (d.starts_with('D') || n.starts_with("D_") || n.contains("DIODE")) && has(&n, &["SMA", "SMB", "SMC", "SOD", "MELF", "DO-214", "POWERDI", "DO-219"]) {
        family = diode_smd(&mut m, &n, &pads);
    } else if !smd && has(&n, &["AXIAL", "DO-41", "DO-35", "DO-201", "DO-15"]) {
        family = axial(&mut m, &n, &d, &pads, inp);
    } else if has(&n, &["CRYSTAL", "OSCILLATOR", "HC49", "HC-49", "XTAL"]) || d == "Y" {
        family = crystal(&mut m, &n, &pads, smd);
    } else if d.starts_with('J') || d == "CN" || d == "CON" || d == "P" || has(&n, &["PINHEADER", "PINSOCKET", "HEADER", "JST", "XT30", "XT60", "XT90", "USB", "TERMINALBLOCK", "BARREL", "CONNECTOR", "CONN_"]) {
        family = connector(&mut m, &n, &pads, smd, inp);
    } else if d.starts_with("SW") || d == "S" || has(&n, &["SW_", "BUTTON", "SWITCH"]) {
        family = switch(&mut m, &n, &pads, inp);
    } else if smd && has(&n, &["BGA", "CSP"]) {
        family = bga(&mut m, &n, &pads, inp);
    } else if smd && has(&n, &["QFN", "DFN", "WSON", "VSON", "USON", "TSON", "XSON", "_SON", "SON-", "LGA", "MLF", "MLP", "PDFN", "LFCSP", "POWERPAK", "-EP"]) && !n.contains("QFP") {
        family = no_lead(&mut m, &n, &pads, inp);
    } else if smd && n.contains("QFP") {
        family = gull_ic(&mut m, &n, &pads, inp, true);
    } else if smd && has(&n, &["SOIC", "SOP", "SSOP", "MSOP", "SO-", "SOT", "TO-252", "TO-263", "TO-269", "DPAK", "SC-70", "SC-88", "SC-74", "SOD-123"]) {
        family = gull_ic(&mut m, &n, &pads, inp, false);
    } else if !smd && n.contains("DIP") {
        family = dip(&mut m, &pads, inp);
    } else if !smd && has(&n, &["TO-220", "TO-247", "TO-92", "TO-126", "TO-3P"]) {
        family = to_tht(&mut m, &n, &pads, th);
    } else if d.starts_with('L') || d == "FB" || has(&n, &["IND", "L_"]) {
        family = power_inductor(&mut m, &n, &pads, inp);
    } else if smd && two && d.starts_with('D') {
        family = diode_smd(&mut m, &n, &pads);
    } else {
        family = fallback(&mut m, &pads, inp);
    }
    if m.v.is_empty() {
        return Gen::PadsOnly("No body");
    }
    m.bake_ao();
    let (lo, hi) = m.bounds();
    Gen::Body(Body { family, height: hi.z.max(0.0), lo: vec2(lo.x, lo.y), hi: vec2(hi.x, hi.y), mesh: m })
}

fn chip(m: &mut Mesh3, n: &str, d: &str, pads: &Pads, inp: &Input) -> String {
    let (l, w, code) = chip_code(n).unwrap_or((2.0, 1.25, "0805".into()));
    let (c, a) = axis2(pads);
    let a = snap(a);
    let is_led = n.contains("LED") || d == "LED";
    let (body, h, kind) = if is_led {
        (WHITE_PLASTIC, (w * 0.75).clamp(0.35, 0.8), "Chip LED")
    } else if d.starts_with('R') {
        (RES_BODY, (w * 0.55).clamp(0.2, 0.6), "Chip resistor")
    } else if d.starts_with('C') {
        (CERAMIC, w.clamp(0.3, 2.5), "Chip capacitor")
    } else if d.starts_with('L') || d == "FB" {
        (mat([64, 64, 68], false, 0.6), (w * 0.8).clamp(0.3, 2.0), if d == "FB" { "Chip ferrite bead" } else { "Chip inductor" })
    } else if d.starts_with('F') {
        (mat([232, 228, 212], false, 0.55), (w * 0.55).clamp(0.3, 0.8), "Chip fuse")
    } else if d.starts_with('D') {
        (BLACK_PLASTIC, (w * 0.6).clamp(0.3, 0.8), "Chip diode")
    } else {
        (RES_BODY, (w * 0.6).clamp(0.3, 1.2), "Chip part")
    };
    let h = inp.hint.map(|x| x.size[2]).filter(|_| !is_led).unwrap_or(h).min(w.max(0.3) * 1.1);
    let t = (l * 0.2).clamp(0.12, 0.6);
    let rr = (w * 0.04).min(0.06);
    m.rbox(c, hx(a, l - 2.0 * t + 0.02, w - 0.02), 0.0, h - 0.01, rr, (h * 0.06).min(0.05), body);
    for s in [-1.0f32, 1.0] {
        m.rbox(c + a * s * (l / 2.0 - t / 2.0), hx(a, t, w), 0.0, h, rr, (h * 0.08).min(0.06), TIN);
    }
    if is_led {
        let col = led_colour(inp.value);
        m.rbox(c, hx(a, l - 2.0 * t - 0.1, w - 0.2), h - 0.02, h + 0.08, 0.05, 0.04, mat(col, false, 0.12));
    }
    if d.starts_with('D') && !is_led {
        m.rect_top(c - a * (l / 2.0 - t - l * 0.12), hx(a, l * 0.1, w - 0.1), h - 0.005, BAND);
    }
    format!("{} {}", kind, code)
}

fn led_colour(v: &str) -> [u8; 3] {
    let v = v.to_uppercase();
    if v.contains("RED") {
        [235, 70, 60]
    } else if v.contains("GREEN") || v.contains("GRN") {
        [90, 220, 110]
    } else if v.contains("BLUE") {
        [80, 130, 240]
    } else if v.contains("YELLOW") || v.contains("AMBER") || v.contains("ORANGE") {
        [250, 200, 60]
    } else {
        [246, 240, 210]
    }
}

fn electrolytic(m: &mut Mesh3, n: &str, pads: &Pads, smd: bool, inp: &Input) -> String {
    let (c, a) = axis2(pads);
    let (dia, hgt) = match n.find("ELEC_").and_then(|k| dims_x(&n[k..], false)) {
        Some((dd, hh)) => (dd, hh),
        None => {
            let dd = after(n, "_D").or_else(|| inp.hint.map(|x| x.size[0])).unwrap_or(5.0);
            let hh = after(n, "_H").or_else(|| inp.hint.map(|x| x.size[2])).unwrap_or(if dd <= 6.3 { 11.0 } else if dd <= 8.0 { 11.5 } else { dd * 1.6 });
            (dd, hh)
        }
    };
    let r = dia / 2.0;
    let minus = a; // pad 1 is the + lead
    let seg_mat = move |nn: Vec2| if nn.dot(minus) > 0.55 { if smd { SLEEVE } else { STRIPE } } else if smd { ALU } else { SLEEVE_BLUE };
    let z0 = if smd {
        // Square plastic seat with the + side corners cut.
        let s = dia / 2.0 + 0.15;
        let ch = s * 0.36;
        let u = a;
        let v = vec2(-a.y, a.x);
        let mut poly = vec![];
        for (pu, pv) in [(s, -s), (s, s), (-s + ch, s), (-s, s - ch), (-s, -s + ch), (-s + ch, -s)] {
            poly.push(c + u * pu + v * pv);
        }
        let bh = (hgt * 0.1).clamp(0.5, 1.0);
        m.prism(&poly, 0.0, bh, mat([34, 34, 36], false, 0.65));
        bh
    } else {
        0.4
    };
    m.cyl(c, r - 0.05, z0, hgt, (r * 0.12).min(0.45), &seg_mat, None);
    // Top: aluminium with the dark polarity segment on the − side.
    let rt = r - 0.05 - (r * 0.12).min(0.45);
    let off = rt * 0.2;
    let k = seg_for(rt) * 2;
    let pts: Vec<Vec2> = (0..k).map(|i| Vec2::from_angle(i as f32 / k as f32 * TAU) * rt).collect();
    let mut light = vec![];
    let mut dark = vec![];
    for i in 0..k {
        let (p, q) = (pts[i], pts[(i + 1) % k]);
        let (dp, dq) = (p.dot(minus), q.dot(minus));
        if dp < off {
            light.push(c + p);
        } else {
            dark.push(c + p);
        }
        if (dp < off) != (dq < off) {
            let t = (off - dp) / (dq - dp);
            let x = c + p + (q - p) * t;
            light.push(x);
            dark.push(x);
        }
    }
    m.flat(&light, hgt, true, ALU_TOP);
    m.flat(&dark, hgt, true, if smd { mat([28, 28, 30], false, 0.5) } else { ALU_TOP });
    if !smd {
        tails(m, pads, inp.board_thickness);
    }
    format!("{} electrolytic capacitor {}×{} mm", if smd { "SMD" } else { "Radial" }, dia, hgt)
}

fn tantalum(m: &mut Mesh3, n: &str, pads: &Pads) -> String {
    let (c, a) = axis2(pads);
    let case = n.find("CASE-").and_then(|k| n[k + 5..].chars().next()).unwrap_or('B');
    let (l, w, h) = match case {
        'A' => (3.2, 1.6, 1.6),
        'C' => (6.0, 3.2, 2.5),
        'D' => (7.3, 4.3, 2.8),
        'E' | 'V' => (7.3, 4.3, 4.0),
        'R' | 'P' => (2.0, 1.25, 1.2),
        _ => (3.5, 2.8, 1.9),
    };
    let a = snap(a);
    m.rbox(c, hx(a, l - 0.4, w), 0.05, h, 0.05, 0.12, TANTALUM);
    m.rect_top(c - a * (l / 2.0 - 0.2 - l * 0.12), hx(a, l * 0.12, w - 0.1), h + 0.004, TANT_BAND);
    for s in [-1.0f32, 1.0] {
        m.beam(vec3(c.x, c.y, 0.08) + vec3(a.x, a.y, 0.0) * s * (l / 2.0 - 0.6), vec3(c.x, c.y, 0.08) + vec3(a.x, a.y, 0.0) * s * (l / 2.0 + 0.05), w * 0.55, 0.16, TIN);
        let e = vec3(c.x, c.y, 0.0) + vec3(a.x, a.y, 0.0) * s * (l / 2.0 - 0.15);
        m.beam(e + vec3(0.0, 0.0, 0.05), e + vec3(0.0, 0.0, h * 0.5), w * 0.55, 0.12, TIN);
    }
    format!("Tantalum capacitor case {}", case)
}

fn led_tht(m: &mut Mesh3, n: &str, pads: &Pads, inp: &Input) -> String {
    let (c, _) = axis2(pads);
    let dia = after(n, "LED_D").or_else(|| after(n, "LED ")).unwrap_or(3.0);
    let r = dia / 2.0;
    let total = inp.hint.map(|x| x.size[2]).unwrap_or(if dia <= 3.0 { 5.3 } else { 8.6 });
    let col = mat(led_colour(inp.value), false, 0.12);
    m.cyl(c, r + 0.4, 0.0, 1.0, 0.1, &|_| col, Some(col));
    m.cyl(c, r, 1.0, total - r, 0.0, &|_| col, None);
    m.dome(vec3(c.x, c.y, total - r), r, col);
    tails(m, pads, inp.board_thickness);
    format!("LED {} mm", dia)
}

fn diode_smd(m: &mut Mesh3, n: &str, pads: &Pads) -> String {
    let (c, a0) = axis2(pads);
    let a = snap(a0);
    let span = pads.first().zip(pads.second()).map(|(p, q)| (Pads::pos(p) - Pads::pos(q)).length()).unwrap_or(3.0);
    let table: [(&str, f32, f32, f32); 14] = [
        ("SMC", 6.9, 5.9, 2.2),
        ("SMB", 4.3, 3.6, 2.2),
        ("SMA", 4.3, 2.6, 2.1),
        ("DO-214AC", 4.3, 2.6, 2.1),
        ("DO-214AA", 4.3, 3.6, 2.2),
        ("POWERDI-123", 2.9, 1.8, 0.98),
        ("SOD-123FL", 2.7, 1.6, 0.98),
        ("SOD-123F", 2.7, 1.6, 0.98),
        ("SOD-123", 2.7, 1.6, 1.15),
        ("SOD-323", 1.7, 1.3, 0.9),
        ("SOD-523", 1.2, 0.8, 0.6),
        ("SOD-923", 0.8, 0.6, 0.4),
        ("MINIMELF", 3.5, 1.5, 1.5),
        ("MELF", 5.0, 2.5, 2.5),
    ];
    let hit = table.iter().find(|t| n.contains(t.0));
    let (name, l, w, h) = hit.map(|t| (t.0.to_string(), t.1, t.2, t.3)).unwrap_or(("SMD".into(), (span * 0.7).max(1.0), (span * 0.4).max(0.6), 1.0));
    let z0 = 0.05;
    m.rbox(c, hx(a, l, w), z0, h, 0.06, (h * 0.12).min(0.18), BLACK_PLASTIC);
    // Cathode band at pad 1.
    m.rect_top(c - a * (l / 2.0 - l * 0.2), hx(a, l * 0.11, w - 0.12), h + 0.004, BAND);
    let flat = name.contains('F') && name.starts_with("SOD") || name.starts_with("POWERDI");
    let jbend = name.starts_with("SM") || name.starts_with("DO-214");
    for (s, p) in [(-1.0f32, pads.first()), (1.0, pads.second())] {
        let Some(p) = p else { continue };
        let pc = Pads::pos(p);
        let lw = (w * 0.5).min(Pads::half(p).dot(vec2(a.y.abs(), a.x.abs())) * 1.6);
        let end = c + a * s * (l / 2.0);
        let out = (pc - end).dot(a * s);
        if jbend {
            m.beam(vec3(end.x, end.y, 0.1) - vec3(a.x, a.y, 0.0) * s * 0.7, vec3(end.x, end.y, 0.1) + vec3(a.x, a.y, 0.0) * s * 0.18, lw, 0.2, TIN);
            let e = vec3(end.x, end.y, 0.0) + vec3(a.x, a.y, 0.0) * s * 0.1;
            m.beam(e + vec3(0.0, 0.0, 0.0), e + vec3(0.0, 0.0, h * 0.55), lw, 0.16, TIN);
        } else if flat {
            m.beam(vec3(end.x, end.y, 0.08) - vec3(a.x, a.y, 0.0) * s * 0.3, vec3(end.x, end.y, 0.08) + vec3(a.x, a.y, 0.0) * s * out.max(0.15), lw, 0.15, TIN);
        } else {
            gull(m, end, a * s, out.max(0.25) + 0.1, lw.min(0.6), h * 0.45, 0.13);
        }
    }
    format!("Diode {}", name)
}

fn axial(m: &mut Mesh3, n: &str, d: &str, pads: &Pads, inp: &Input) -> String {
    let (c, a) = axis2(pads);
    let a = snap(a);
    let (l, dia) = if n.contains("DO-41") {
        (5.2, 2.7)
    } else if n.contains("DO-35") {
        (4.0, 2.0)
    } else if n.contains("DO-201") {
        (9.5, 5.3)
    } else if n.contains("DO-15") {
        (7.6, 3.6)
    } else {
        (after(n, "_L").or_else(|| inp.hint.map(|x| x.size[1])).unwrap_or(6.3), after(n, "_D").or_else(|| inp.hint.map(|x| x.size[0])).unwrap_or(2.5))
    };
    let r = dia / 2.0;
    let zc = r + 0.4;
    let p0 = vec3(c.x, c.y, zc) - vec3(a.x, a.y, 0.0) * (l / 2.0);
    let p1 = vec3(c.x, c.y, zc) + vec3(a.x, a.y, 0.0) * (l / 2.0);
    let diode = d.starts_with('D');
    m.tube(p0, p1, r, true, if diode { BLACK_PLASTIC } else { RES_AXIAL });
    let av = vec3(a.x, a.y, 0.0);
    if diode {
        m.tube(p0 + av * (l * 0.1), p0 + av * (l * 0.22), r + 0.02, false, BAND);
    } else {
        for (k, col) in resistor_bands(inp.value).iter().enumerate() {
            let t = 0.16 + k as f32 * 0.16 + if k == 3 { 0.1 } else { 0.0 };
            m.tube(p0 + av * (l * t), p0 + av * (l * (t + 0.08)), r + 0.02, false, mat(*col, k == 3, 0.4));
        }
    }
    let lead = (dia * 0.22).clamp(0.5, 0.8);
    for (p, s) in [(pads.first(), -1.0f32), (pads.second(), 1.0)] {
        let Some(p) = p else { continue };
        let q = Pads::pos(p);
        let end = vec3(c.x, c.y, zc) + av * s * (l / 2.0);
        m.tube(end, vec3(q.x, q.y, zc), lead / 2.0, false, TIN);
        m.tube(vec3(q.x, q.y, zc), vec3(q.x, q.y, -(inp.board_thickness + 1.2)), lead / 2.0, false, TIN);
    }
    format!("Axial {} {}×{} mm", if diode { "diode" } else { "resistor" }, l, dia)
}

/// Colour bands of a resistor value (three bands + gold tolerance).
fn resistor_bands(v: &str) -> Vec<[u8; 3]> {
    const C: [[u8; 3]; 10] = [[20, 20, 20], [120, 70, 30], [200, 30, 30], [235, 120, 30], [235, 210, 40], [40, 150, 60], [40, 70, 200], [140, 60, 170], [130, 130, 130], [245, 245, 245]];
    let s = v.trim().to_uppercase().replace('Ω', "").replace("OHM", "").replace('R', ".");
    let (mul, s2) = if let Some(k) = s.find('K') {
        (1e3, s.replacen('K', if k + 1 < s.len() { "." } else { "" }, 1))
    } else if let Some(k) = s.find('M') {
        (1e6, s.replacen('M', if k + 1 < s.len() { "." } else { "" }, 1))
    } else {
        (1.0, s.clone())
    };
    let val = s2.trim_end_matches('.').parse::<f64>().map(|x| x * mul).unwrap_or(0.0);
    if val <= 0.0 {
        return vec![C[1], C[0], C[2], [212, 175, 55]];
    }
    let e = val.log10().floor() as i32 - 1;
    let sig = (val / 10f64.powi(e)).round() as i32;
    let (d1, d2) = ((sig / 10).clamp(0, 9) as usize, (sig % 10).clamp(0, 9) as usize);
    let mulc = if e >= 0 { C[(e as usize).min(9)] } else { [212, 175, 55] };
    vec![C[d1], C[d2], mulc, [212, 175, 55]]
}

fn crystal(m: &mut Mesh3, n: &str, pads: &Pads, smd: bool) -> String {
    let (lo, hi) = pads.bbox();
    let c = (lo + hi) * 0.5;
    if smd {
        let (a, b) = dims_x(n, true).or_else(|| {
            let code = chip_code(n).map(|x| (x.0, x.1));
            code
        }).unwrap_or(((hi.x - lo.x).max(1.6), (hi.y - lo.y).max(1.2)));
        let ext = hi - lo;
        let (wx, wy) = if (ext.x >= ext.y) == (a >= b) { (a, b) } else { (b, a) };
        let h = if a.max(b) <= 2.6 { 0.6 } else if a.max(b) <= 3.3 { 0.8 } else { 1.1 };
        m.rbox(c, vec2(wx, wy) * 0.5, 0.0, 0.28, 0.05, 0.0, BASE_CERAMIC);
        m.rbox(c, vec2(wx, wy) * 0.5 - vec2(0.15, 0.15), 0.28, h, 0.1, 0.06, LID);
        format!("SMD crystal {}×{} mm", a, b)
    } else {
        let (pc, ax) = axis2(pads);
        let ax = snap(ax);
        let vertical = n.contains("VERTICAL") || n.contains("HC49-U_") || n.contains("HC-49U");
        let (l, w, h) = if vertical { (11.0, 4.65, 13.5) } else { (11.0, 4.65, 3.6) };
        m.rbox(pc, hx(ax, l, w), 0.0, h, w / 2.0 - 0.05, 0.5, LID);
        tails(m, pads, 1.6);
        format!("Crystal HC-49 ({})", if vertical { "tall" } else { "low" })
    }
}

fn connector(m: &mut Mesh3, n: &str, pads: &Pads, smd: bool, inp: &Input) -> String {
    let (lo, hi) = pads.centers();
    let (blo, bhi) = pads.bbox();
    let c = (blo + bhi) * 0.5;
    let th = inp.board_thickness;
    let pitch = after(n, "_P").unwrap_or(2.54);
    let pitch = if pitch > 0.5 && pitch < 10.5 { pitch } else { 2.54 };
    let rows_x = pads.distinct(true) <= pads.distinct(false);
    let cc = (lo + hi) * 0.5;
    if has(n, &["PINHEADER", "HEADER 1X", "PIN_HEADER"]) && !smd {
        let s = pitch / 2.54;
        let half = (hi - lo) * 0.5 + Vec2::splat(pitch / 2.0 - 0.02);
        let bh = 2.5 * s;
        m.rbox(cc, half, 0.0, bh, 0.05, 0.12, mat([26, 26, 28], false, 0.65));
        for p in &pads.all {
            let q = Pads::pos(p);
            m.beam(vec3(q.x, q.y, -(th + 3.0 * s)), vec3(q.x, q.y, bh + 6.0 * s), 0.64 * s, 0.64 * s, GOLD);
        }
        return format!("Pin header {:.2} mm", pitch);
    }
    if has(n, &["PINSOCKET", "PIN_SOCKET"]) && !smd {
        let s = pitch / 2.54;
        let half = (hi - lo) * 0.5 + Vec2::splat(pitch / 2.0 - 0.02);
        let bh = 8.5 * s;
        m.rbox(cc, half, 0.0, bh, 0.05, 0.12, mat([26, 26, 28], false, 0.65));
        for p in &pads.all {
            m.rect_top(Pads::pos(p), Vec2::splat(0.5 * s), bh + 0.004, OPENING);
        }
        tails(m, pads, th);
        return format!("Pin socket {:.2} mm", pitch);
    }
    if has(n, &["XT30", "XT60", "XT90"]) {
        let (pc, ax) = axis2(pads);
        let ax = snap(ax);
        let (l, w, h, hole) = if n.contains("XT90") { (21.0, 10.5, 12.0, 2.6) } else if n.contains("XT60") { (15.8, 8.2, 10.0, 2.0) } else { (10.2, 5.2, 8.0, 1.45) };
        let u = ax;
        let v = vec2(-ax.y, ax.x);
        let (hl, hw) = (l / 2.0, w / 2.0);
        let ch = hw * 0.55;
        let poly: Vec<Vec2> = [(hl, -hw), (hl, hw), (-hl + ch, hw), (-hl, hw - ch), (-hl, -hw + ch), (-hl + ch, -hw)].iter().map(|(a, b)| pc + u * *a + v * *b).collect();
        m.prism(&poly, 0.0, h, YELLOW_NYLON);
        for p in &pads.all {
            let q = Pads::pos(p);
            m.disc(q, hole, h + 0.004, OPENING);
            m.disc(q, hole * 0.66, h + 0.008, GOLD);
            m.disc(q, hole * 0.4, h + 0.012, OPENING);
        }
        tails(m, pads, th);
        return format!("{} power connector", if n.contains("XT90") { "XT90" } else if n.contains("XT60") { "XT60" } else { "XT30" });
    }
    if n.contains("USB") {
        let half = if inp.fp.court.x > 0.5 { vec2(inp.fp.court.x, inp.fp.court.y) - Vec2::splat(0.3) } else { (bhi - blo) * 0.5 };
        let h = if n.contains("USB_C") || n.contains("USB-C") || n.contains("TYPE-C") { 3.2 } else if n.contains("MICRO") { 2.6 } else if n.contains("MINI") { 3.9 } else if n.contains("USB_B") && !n.contains("MICRO") && !n.contains("MINI") { 11.0 } else { 4.5 };
        m.rbox(Vec2::ZERO, half, 0.0, h, 0.4, 0.3, LID);
        if !smd {
            tails(m, pads, th);
        }
        return "USB connector".into();
    }
    if n.contains("TERMINALBLOCK") {
        let along_x = !rows_x || pads.distinct(true) > 1;
        let (lt, wt) = if pitch >= 5.0 { (7.6, 10.0) } else { (7.0, 8.5) };
        let half = if along_x { vec2((hi.x - lo.x) / 2.0 + pitch / 2.0, lt / 2.0) } else { vec2(lt / 2.0, (hi.y - lo.y) / 2.0 + pitch / 2.0) };
        let col = if n.contains("WAGO") || n.contains("BLUE") { mat([40, 90, 170], false, 0.5) } else { TERMINAL_GREEN };
        m.rbox(cc, half, 0.0, wt, 0.1, 0.2, col);
        for p in &pads.all {
            let q = Pads::pos(p);
            m.disc(q, pitch * 0.32, wt + 0.004, TIN);
            let sv = if along_x { vec3(0.0, pitch * 0.25, 0.0) } else { vec3(pitch * 0.25, 0.0, 0.0) };
            m.beam(vec3(q.x, q.y, wt + 0.01) - sv, vec3(q.x, q.y, wt + 0.01) + sv, 0.25, 0.02, OPENING);
        }
        tails(m, pads, th);
        return format!("Terminal block {:.2} mm", pitch);
    }
    if n.contains("JST") {
        let series = ["PH", "XH", "SH", "GH", "ZH", "EH", "VH", "PA", "XA", "NV"].iter().find(|s| n.contains(&format!("JST_{}", s))).copied().unwrap_or("PH");
        let h = match series {
            "XH" => 7.0,
            "SH" => 2.9,
            "GH" => 4.25,
            "ZH" => 5.0,
            "EH" => 6.0,
            "VH" => 13.0,
            _ => if smd { 4.5 } else { 6.0 },
        };
        let half = if smd { (bhi - blo) * 0.5 + Vec2::splat(0.2) } else if rows_x { vec2(2.25, (hi.y - lo.y) / 2.0 + 1.95) } else { vec2((hi.x - lo.x) / 2.0 + 1.95, 2.25) };
        let centre = if smd { c } else { cc };
        m.rbox(centre, half, 0.0, h, 0.08, 0.15, BEIGE);
        m.rect_top(centre, half - Vec2::splat(0.5), h + 0.004, mat([70, 64, 50], false, 0.8));
        if !smd {
            tails(m, pads, th);
        }
        return format!("JST {} connector", series);
    }
    // Any other connector: a dark housing over its pins.
    let generic_h = inp.hint.map(|x| x.size[2]).unwrap_or(if smd { 2.5 } else { 5.0 });
    let half = (bhi - blo) * 0.5 + Vec2::splat(if smd { 0.1 } else { 0.9 });
    let col = inp.hint.map(|x| mat(x.color, false, 0.6)).unwrap_or(mat([30, 30, 32], false, 0.6));
    m.rbox(c, half, 0.0, generic_h, 0.08, 0.15, col);
    m.rect_top(c, half - Vec2::splat(0.6).min(half * 0.5), generic_h + 0.004, OPENING);
    if !smd {
        tails(m, pads, th);
    }
    "Connector".into()
}

fn switch(m: &mut Mesh3, n: &str, pads: &Pads, inp: &Input) -> String {
    let (blo, bhi) = pads.bbox();
    let (lo, hi) = pads.centers();
    let c = (lo + hi) * 0.5;
    let tact6 = n.contains("6MM") || n.contains("6X6") || n.contains("PUSH_6");
    let half = if tact6 { vec2(3.0, 3.0) } else { ((bhi - blo) * 0.5 - Vec2::splat(0.4)).max(Vec2::splat(1.0)) };
    let h = inp.hint.map(|x| x.size[2]).unwrap_or(if tact6 { 4.3 } else { 1.8 });
    let base = h * 0.72;
    m.rbox(c, half, 0.0, base, 0.1, 0.1, BLACK_PLASTIC);
    m.rbox(c, half - Vec2::splat(0.05), base, base + 0.12, 0.2, 0.03, TIN);
    m.cyl(c, half.x.min(half.y) * 0.55, base + 0.12, h, 0.15, &|_| mat([24, 24, 26], false, 0.6), Some(mat([24, 24, 26], false, 0.6)));
    tails(m, pads, inp.board_thickness);
    "Push button".into()
}

fn bga(m: &mut Mesh3, n: &str, pads: &Pads, inp: &Input) -> String {
    let (blo, bhi) = pads.bbox();
    let c = (blo + bhi) * 0.5;
    let half = dims_x(n, true).map(|(a, b)| vec2(a, b) * 0.5).unwrap_or((bhi - blo) * 0.5 + Vec2::splat(0.6));
    let h = inp.hint.map(|x| x.size[2]).unwrap_or(1.2);
    for p in &pads.all {
        let q = Pads::pos(p);
        let r = Pads::half(p).x.min(Pads::half(p).y) * 0.9;
        m.cyl(q, r, 0.0, 0.3, 0.0, &|_| TIN, None);
    }
    m.rbox(c, half, 0.3, 0.65, 0.05, 0.0, BGA_SUB);
    m.rbox(c, half - Vec2::splat(0.25), 0.65, h, 0.05, 0.08, BLACK_PLASTIC);
    pin1_dot(m, c, half - Vec2::splat(0.25), h, pads.first());
    format!("BGA {}×{} mm", half.x * 2.0, half.y * 2.0)
}

fn no_lead(m: &mut Mesh3, n: &str, pads: &Pads, _inp: &Input) -> String {
    let (blo, bhi) = pads.bbox();
    let ext = bhi - blo;
    let dims = dims_lw(n).map(|(l, w, _)| (l, w)).or_else(|| dims_x(n, true));
    let c = (blo + bhi) * 0.5;
    let half = match dims {
        Some((a, b)) => {
            if (ext.x >= ext.y) == (a >= b) {
                vec2(a, b) * 0.5
            } else {
                vec2(b, a) * 0.5
            }
        }
        None => (ext * 0.5 - Vec2::splat(0.25)).max(Vec2::splat(0.5)),
    };
    let h = dims_lw(n).and_then(|x| x.2).unwrap_or(if has(n, &["UQFN", "XQFN", "USON", "XSON", "X2SON", "UDFN"]) {
        0.55
    } else if has(n, &["WQFN", "WSON", "WDFN", "TQFN", "TDFN"]) {
        0.75
    } else if n.contains("LGA") {
        1.0
    } else {
        0.9
    });
    m.rbox(c, half, 0.0, h, 0.04, 0.05, BLACK_PLASTIC);
    for p in &pads.all {
        let q = Pads::pos(p);
        let (u, out) = side_of(c, half, q);
        let ph = Pads::half(p);
        if out < -0.6 && (q - c).abs().max_element() < half.min_element() - 0.4 {
            continue; // exposed pad under the body
        }
        let lat = if u.x != 0.0 { ph.y } else { ph.x };
        let lw = (lat * 1.5).min(lat * 2.0 - 0.05).max(0.15).min(if lat > 0.5 { lat * 1.8 } else { 0.32 });
        let edge = if u.x != 0.0 { vec2(c.x + u.x * half.x, q.y) } else { vec2(q.x, c.y + u.y * half.y) };
        let inner = edge - u * 0.4;
        let mid = (inner + edge + u * 0.02) * 0.5;
        let hh = if u.x != 0.0 { vec2(0.21, lw / 2.0) } else { vec2(lw / 2.0, 0.21) };
        m.rbox(mid, hh, -0.0, 0.2, 0.0, 0.0, TIN);
    }
    pin1_dot(m, c, half, h, pads.first());
    let fam = ["VQFN", "WQFN", "UQFN", "QFN", "PDFN", "WDFN", "DFN", "WSON", "VSON", "USON", "SON", "LGA"].iter().find(|k| n.contains(*k)).copied().unwrap_or("QFN");
    format!("{} {}×{} mm", fam, half.x * 2.0, half.y * 2.0)
}

fn gull_ic(m: &mut Mesh3, n: &str, pads: &Pads, inp: &Input, quad: bool) -> String {
    let (lo, hi) = pads.centers();
    let c = (lo + hi) * 0.5;
    let (blo, bhi) = pads.bbox();
    let rows_x = pads.distinct(true) <= pads.distinct(false);
    let table: [(&str, f32, f32, f32); 19] = [
        ("SOT-223", 3.5, 6.5, 1.65),
        ("SOT-23-5", 1.6, 2.9, 1.1),
        ("SOT-23-6", 1.6, 2.9, 1.1),
        ("SOT-23-8", 1.6, 2.9, 1.1),
        ("TSOT-23", 1.6, 2.9, 1.0),
        ("SOT-23", 1.3, 2.9, 1.05),
        ("SOT-323", 1.25, 2.0, 0.95),
        ("SC-70", 1.25, 2.0, 0.95),
        ("SOT-363", 1.25, 2.0, 0.95),
        ("SC-88", 1.25, 2.0, 0.95),
        ("SOT-563", 1.2, 1.6, 0.55),
        ("SOT-666", 1.2, 1.6, 0.55),
        ("SOT-89", 2.5, 4.5, 1.5),
        ("SOT-143", 1.3, 2.9, 1.05),
        ("TO-252", 6.1, 6.6, 2.3),
        ("DPAK", 6.1, 6.6, 2.3),
        ("TO-263", 9.0, 10.2, 4.4),
        ("D2PAK", 9.0, 10.2, 4.4),
        ("SC-74", 1.6, 2.9, 1.1),
    ];
    let hit = table.iter().find(|t| n.contains(t.0)).copied();
    let h_default = if has(n, &["TSSOP", "MSOP", "VSSOP", "TQFP", "HTSSOP"]) {
        1.1
    } else if n.contains("SSOP") {
        1.75
    } else if n.contains("LQFP") {
        1.5
    } else if n.contains("QFP") {
        2.2
    } else {
        1.65
    };
    let (across, along, h, name) = if let Some(t) = hit {
        (t.1, t.2, t.3, t.0.to_string())
    } else if let Some((a, b)) = dims_x(n, true) {
        (a, b, inp.hint.map(|x| x.size[2]).unwrap_or(h_default), n.split('_').next().unwrap_or("IC").to_string())
    } else {
        // Body from the pads: up to just past the inner ends of the pads.
        let ext = if quad { (hi - lo).min_element() } else if rows_x { hi.x - lo.x } else { hi.y - lo.y };
        let plen = pads.all.iter().map(|p| if rows_x { Pads::half(p).x } else { Pads::half(p).y }).fold(0.0f32, f32::max) * 2.0;
        let acr = (ext - plen + 0.5).max(0.8);
        let alg = if rows_x { bhi.y - blo.y } else { bhi.x - blo.x } + 0.3;
        (acr, alg, inp.hint.map(|x| x.size[2]).unwrap_or(h_default), n.split(|c| c == '_' || c == ' ').next().unwrap_or("IC").to_string())
    };
    let half = if quad {
        vec2(across.min(along), across.min(along)) * 0.5
    } else if rows_x {
        vec2(across, along) * 0.5
    } else {
        vec2(along, across) * 0.5
    };
    // The tab of power packages (much bigger than the other pads) sits under the body.
    let areas: Vec<f32> = pads.all.iter().map(|p| p.size.x * p.size.y).collect();
    let mut sorted = areas.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = sorted[sorted.len() / 2];
    let standoff = 0.08;
    let small = h < 1.2;
    m.rbox(c, half, standoff, h, 0.04, if small { 0.08 } else { 0.14 }, BLACK_PLASTIC);
    let t = if h > 2.0 { 0.25 } else if small { 0.12 } else { 0.18 };
    for (k, p) in pads.all.iter().enumerate() {
        let q = Pads::pos(p);
        let (u, _) = side_of(c, half, q);
        let ph = Pads::half(p);
        let lat = if u.x != 0.0 { ph.y } else { ph.x };
        let along_len = if u.x != 0.0 { ph.x } else { ph.y };
        let tab = areas[k] > median * 3.0;
        let lw = if tab { lat * 1.7 } else { (lat * 1.5).min(0.5).min(lat * 2.0 - 0.05) };
        let edge = if u.x != 0.0 { vec2(c.x + u.x * half.x, q.y) } else { vec2(q.x, c.y + u.y * half.y) };
        let far = (q - edge).dot(u) + along_len * 0.3;
        if far < 0.1 {
            continue;
        }
        gull(m, edge, u, far, lw, standoff + (h - standoff) * 0.38, t);
    }
    if !n.contains("SOT-23") && !n.contains("SOT-3") && !n.contains("SC-") && half.min_element() > 0.9 {
        pin1_dot(m, c, half, h, pads.first());
    }
    format!("{} {}×{} mm", name, across, along)
}

fn dip(m: &mut Mesh3, pads: &Pads, inp: &Input) -> String {
    let (lo, hi) = pads.centers();
    let c = (lo + hi) * 0.5;
    let rows_x = pads.distinct(true) <= pads.distinct(false);
    let row = if rows_x { hi.x - lo.x } else { hi.y - lo.y };
    let len = if rows_x { hi.y - lo.y } else { hi.x - lo.x } + 1.6;
    let half = if rows_x { vec2((row - 1.3) / 2.0, len / 2.0) } else { vec2(len / 2.0, (row - 1.3) / 2.0) };
    let top = inp.hint.map(|x| x.size[2]).unwrap_or(3.3) + 0.5;
    let th = inp.board_thickness;
    m.rbox(c, half, 0.5, top, 0.05, 0.2, BLACK_PLASTIC);
    // Notch at the pin-1 end.
    if let Some(p1) = pads.first() {
        let along = if rows_x { vec2(0.0, (Pads::pos(p1).y - c.y).signum()) } else { vec2((Pads::pos(p1).x - c.x).signum(), 0.0) };
        let end = c + along * (half.dot(along.abs()) - 0.05);
        m.disc(end, 0.7, top + 0.004, OPENING);
        pin1_dot(m, c, half, top, Some(p1));
    }
    for p in &pads.all {
        let q = Pads::pos(p);
        let (u, _) = side_of(c, half, q);
        let edge = if u.x != 0.0 { vec2(c.x + u.x * half.x, q.y) } else { vec2(q.x, c.y + u.y * half.y) };
        m.beam(vec3(edge.x, edge.y, 1.3), vec3(q.x, q.y, 1.3) + vec3(u.x, u.y, 0.0) * 0.12, 1.3, 0.25, TIN);
        m.beam(vec3(q.x, q.y, 1.4), vec3(q.x, q.y, 0.0), 0.9, 0.25, TIN);
        m.beam(vec3(q.x, q.y, 0.0), vec3(q.x, q.y, -(th + 1.0)), 0.45, 0.25, TIN);
    }
    format!("DIP-{}", pads.all.len())
}

fn to_tht(m: &mut Mesh3, n: &str, pads: &Pads, th: f32) -> String {
    let (lo, hi) = pads.centers();
    let c = (lo + hi) * 0.5;
    let ax = if hi.x - lo.x >= hi.y - lo.y { Vec2::X } else { Vec2::Y };
    let v = vec2(-ax.y, ax.x);
    if n.contains("TO-92") {
        m.cyl(c, 2.4, 0.5, 5.3, 0.2, &|_| BLACK_PLASTIC, Some(BLACK_PLASTIC));
        for p in &pads.all {
            let q = Pads::pos(p);
            m.beam(vec3(q.x, q.y, 0.6), vec3(q.x, q.y, -(th + 1.0)), 0.45, 0.4, TIN);
        }
        return "TO-92".into();
    }
    let (w, d, hb, tab) = if n.contains("TO-247") { (15.9, 5.0, 20.8, 0.0) } else if n.contains("TO-126") { (8.0, 3.2, 11.0, 0.0) } else { (10.0, 4.5, 9.0, 6.5) };
    let bc = c + v * (d * 0.25);
    m.rbox(bc, hx(ax, w, d), 3.0, 3.0 + hb, 0.05, 0.15, BLACK_PLASTIC);
    if tab > 0.0 {
        m.rbox(bc + v * (d / 2.0 - 0.65), hx(ax, w, 1.3), 3.0 + hb, 3.0 + hb + tab, 0.3, 0.05, TIN);
    }
    for p in &pads.all {
        let q = Pads::pos(p);
        m.beam(vec3(q.x, q.y, 3.2), vec3(q.x, q.y, -(th + 1.0)), 0.8, 0.5, TIN);
    }
    format!("{} (upright)", if n.contains("TO-247") { "TO-247" } else if n.contains("TO-126") { "TO-126" } else { "TO-220" })
}

fn power_inductor(m: &mut Mesh3, n: &str, pads: &Pads, inp: &Input) -> String {
    let (blo, bhi) = pads.bbox();
    let ext = bhi - blo;
    let c = if inp.fp.court.x > 0.0 && ((blo + bhi) * 0.5).length() < 0.6 { Vec2::ZERO } else { (blo + bhi) * 0.5 };
    let lw = dims_lw(n);
    let code = inductor_code(n);
    let (a, b) = lw.map(|x| (x.0, x.1)).or_else(|| dims_x(n, true)).or_else(|| code.map(|x| (x.0, x.0))).unwrap_or_else(|| {
        let ct = vec2(inp.fp.court.x, inp.fp.court.y) * 2.0 - Vec2::splat(0.5);
        if ct.x > 0.5 {
            (ct.x, ct.y)
        } else {
            (ext.x, ext.y)
        }
    });
    let (wx, wy) = if (ext.x >= ext.y) == (a >= b) { (a, b) } else { (b, a) };
    let h = lw.and_then(|x| x.2).or_else(|| code.map(|x| x.1)).or_else(|| inp.hint.map(|x| x.size[2])).unwrap_or((a.min(b) * 0.6).clamp(1.0, 6.0));
    let half = vec2(wx, wy) * 0.5;
    m.rbox(c, half, 0.0, h, (half.min_element() * 0.12).min(0.6), (h * 0.06).clamp(0.08, 0.35), MATTE_BLACK);
    // Terminals: tin showing at the bottom edges over the pads.
    for p in &pads.all {
        let q = Pads::pos(p);
        let ph = Pads::half(p);
        let plo = (q - ph).max(c - half - Vec2::splat(0.05));
        let phi = (q + ph).min(c + half + Vec2::splat(0.05));
        if phi.x > plo.x && phi.y > plo.y {
            m.rbox((plo + phi) * 0.5, (phi - plo) * 0.5, 0.0, 0.25, 0.0, 0.0, TIN);
        }
    }
    let label = n.split(|c| c == '_' || c == ':').find(|s| inductor_code(s).is_some()).unwrap_or("");
    format!("Power inductor {}{}×{}×{} mm", if label.is_empty() { String::new() } else { format!("{} ", label) }, wx.max(wy), wx.min(wy), h)
}

fn fallback(m: &mut Mesh3, pads: &Pads, inp: &Input) -> String {
    let (blo, bhi) = pads.bbox();
    let centred = ((blo + bhi) * 0.5).length() < 0.6 && inp.fp.court.x > 0.3;
    let (c, half) = if centred { (Vec2::ZERO, vec2(inp.fp.court.x, inp.fp.court.y) - Vec2::splat(0.25)) } else { ((blo + bhi) * 0.5, (bhi - blo) * 0.5 + Vec2::splat(0.3)) };
    let half = half.max(Vec2::splat(0.3));
    let tht = pads.tht();
    let h = inp.hint.map(|x| x.size[2]).unwrap_or(if tht { 5.0 } else { 1.0 }).max(0.3);
    let col = inp.hint.map(|x| mat(x.color, false, 0.55)).unwrap_or(BLACK_PLASTIC);
    m.rbox(c, half, if tht { 0.3 } else { 0.0 }, h, (half.min_element() * 0.1).min(0.3), (h * 0.08).min(0.2), col);
    if tht {
        tails(m, pads, inp.board_thickness);
    }
    "Generic body (from the courtyard)".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_package_names() {
        assert_eq!(chip_code("R_0603_1608METRIC").map(|x| x.2), Some("0603".into()));
        assert_eq!(chip_code("C_1210_3225METRIC").map(|x| (x.0, x.1)), Some((3.2, 2.5)));
        assert_eq!(chip_code("0805").map(|x| x.0), Some(2.0));
        assert_eq!(dims_x("CP_ELEC_6.3X7.7", false), Some((6.3, 7.7)));
        assert_eq!(dims_x("QFN-24-1EP_4X4MM_P0.5MM", true), Some((4.0, 4.0)));
        assert_eq!(dims_lw("VQFN-24_L4.0-W4.0-P0.50-BL-EP").map(|x| (x.0, x.1)), Some((4.0, 4.0)));
        assert_eq!(inductor_code("L_COILCRAFT_XAL6060-XXX"), Some((6.0, 6.0)));
        assert_eq!(inductor_code("IND-SMD_L5.0-W5.0_CKNR5040B"), Some((5.0, 4.0)));
        assert_eq!(resistor_bands("330").len(), 4);
    }
}
