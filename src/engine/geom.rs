//! Small 2D geometry kit used by every part of the engine (no UI dependency).

use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        pt(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        pt(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Pt {
    type Output = Pt;
    fn mul(self, s: f32) -> Pt {
        pt(self.x * s, self.y * s)
    }
}
impl Neg for Pt {
    type Output = Pt;
    fn neg(self) -> Pt {
        pt(-self.x, -self.y)
    }
}

impl Pt {
    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn dist(self, o: Pt) -> f32 {
        (self - o).len()
    }
    pub fn dot(self, o: Pt) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: Pt) -> f32 {
        self.x * o.y - self.y * o.x
    }
    /// Rotate by `r` quarter turns, counter-clockwise as seen on screen (y points down).
    pub fn rot(self, r: u8) -> Pt {
        match r % 4 {
            0 => self,
            1 => pt(self.y, -self.x),
            2 => pt(-self.x, -self.y),
            _ => pt(-self.y, self.x),
        }
    }
    pub fn mirror_x(self) -> Pt {
        pt(-self.x, self.y)
    }
    pub fn snap(self, g: f32) -> Pt {
        if g <= 0.0 {
            return self;
        }
        pt((self.x / g).round() * g, (self.y / g).round() * g)
    }
    pub fn near(self, o: Pt, eps: f32) -> bool {
        (self.x - o.x).abs() <= eps && (self.y - o.y).abs() <= eps
    }
    pub fn key(self) -> (i32, i32) {
        ((self.x * 100.0).round() as i32, (self.y * 100.0).round() as i32)
    }
}

/// Axis aligned rectangle.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bx {
    pub min: Pt,
    pub max: Pt,
}

impl Bx {
    pub fn new(a: Pt, b: Pt) -> Bx {
        Bx { min: pt(a.x.min(b.x), a.y.min(b.y)), max: pt(a.x.max(b.x), a.y.max(b.y)) }
    }
    pub fn around(c: Pt, half: Pt) -> Bx {
        Bx { min: c - half, max: c + half }
    }
    pub fn empty() -> Bx {
        Bx { min: pt(f32::MAX, f32::MAX), max: pt(f32::MIN, f32::MIN) }
    }
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }
    pub fn add_pt(&mut self, p: Pt) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }
    pub fn union(&self, o: &Bx) -> Bx {
        let mut b = *self;
        if !o.is_empty() {
            b.add_pt(o.min);
            b.add_pt(o.max);
        }
        b
    }
    pub fn grow(&self, d: f32) -> Bx {
        Bx { min: self.min - pt(d, d), max: self.max + pt(d, d) }
    }
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn overlaps(&self, o: &Bx) -> bool {
        self.min.x <= o.max.x && self.max.x >= o.min.x && self.min.y <= o.max.y && self.max.y >= o.min.y
    }
    pub fn center(&self) -> Pt {
        (self.min + self.max) * 0.5
    }
    pub fn w(&self) -> f32 {
        self.max.x - self.min.x
    }
    pub fn h(&self) -> f32 {
        self.max.y - self.min.y
    }
    pub fn corners(&self) -> [Pt; 4] {
        [self.min, pt(self.max.x, self.min.y), self.max, pt(self.min.x, self.max.y)]
    }
}

pub fn dist_pt_seg(p: Pt, a: Pt, b: Pt) -> f32 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    if l2 < 1e-12 {
        return p.dist(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.dist(a + ab * t)
}

pub fn closest_on_seg(p: Pt, a: Pt, b: Pt) -> Pt {
    let ab = b - a;
    let l2 = ab.dot(ab);
    if l2 < 1e-12 {
        return a;
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    a + ab * t
}

pub fn segs_intersect(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let d1 = (b - a).cross(c - a);
    let d2 = (b - a).cross(d - a);
    let d3 = (d - c).cross(a - c);
    let d4 = (d - c).cross(b - c);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

pub fn dist_seg_seg(a: Pt, b: Pt, c: Pt, d: Pt) -> f32 {
    if segs_intersect(a, b, c, d) {
        return 0.0;
    }
    dist_pt_seg(a, c, d).min(dist_pt_seg(b, c, d)).min(dist_pt_seg(c, a, b)).min(dist_pt_seg(d, a, b))
}

pub fn dist_box_box(a: &Bx, b: &Bx) -> f32 {
    let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x).max(0.0);
    let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

pub fn dist_seg_box(a: Pt, b: Pt, bx: &Bx) -> f32 {
    if bx.contains(a) || bx.contains(b) {
        return 0.0;
    }
    let c = bx.corners();
    let mut best = f32::MAX;
    for i in 0..4 {
        best = best.min(dist_seg_seg(a, b, c[i], c[(i + 1) % 4]));
    }
    best
}

pub fn point_in_poly(p: Pt, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-12) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn poly_area(poly: &[Pt]) -> f32 {
    let n = poly.len();
    let mut s = 0.0;
    for i in 0..n {
        s += poly[i].cross(poly[(i + 1) % n]);
    }
    s * 0.5
}

/// Ear-clipping triangulation for simple polygons. Returns index triples.
pub fn triangulate(poly: &[Pt]) -> Vec<[usize; 3]> {
    let n = poly.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    let ccw = poly_area(poly) > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            let cr = (b - a).cross(c - b);
            if (cr > 0.0) != ccw || cr.abs() < 1e-9 {
                continue;
            }
            let mut ear = true;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_tri(poly[j], a, b, c) {
                    ear = false;
                    break;
                }
            }
            if ear {
                out.push([ia, ib, ic]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    } else if out.is_empty() {
        for i in 1..n - 1 {
            out.push([0, i, i + 1]);
        }
    }
    out
}

fn point_in_tri(p: Pt, a: Pt, b: Pt, c: Pt) -> bool {
    let d1 = (b - a).cross(p - a);
    let d2 = (c - b).cross(p - b);
    let d3 = (a - c).cross(p - c);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Snap the direction from `a` to `b` to the nearest multiple of 45 degrees.
pub fn snap45(a: Pt, b: Pt) -> Pt {
    let d = b - a;
    let ang = d.y.atan2(d.x);
    let step = std::f32::consts::FRAC_PI_4;
    let s = (ang / step).round() * step;
    let l = d.len();
    let dir = pt(s.cos(), s.sin());
    let proj = d.dot(dir).max(0.0).min(l * 2.0);
    a + dir * proj
}

/// Route a two-segment 45-degree path from a to b (straight first, then diagonal).
pub fn route45(a: Pt, b: Pt) -> Vec<Pt> {
    let d = b - a;
    let (ax, ay) = (d.x.abs(), d.y.abs());
    if ax < 1e-6 || ay < 1e-6 || (ax - ay).abs() < 1e-4 {
        return vec![a, b];
    }
    let sx = d.x.signum();
    let sy = d.y.signum();
    let mid = if ax > ay { pt(a.x + sx * (ax - ay), a.y) } else { pt(a.x, a.y + sy * (ay - ax)) };
    vec![a, mid, b]
}

/// Orthogonal L-shaped path for schematic wires.
pub fn route_ortho(a: Pt, b: Pt, horizontal_first: bool) -> Vec<Pt> {
    if (a.x - b.x).abs() < 1e-4 || (a.y - b.y).abs() < 1e-4 {
        return vec![a, b];
    }
    let mid = if horizontal_first { pt(b.x, a.y) } else { pt(a.x, b.y) };
    vec![a, mid, b]
}
