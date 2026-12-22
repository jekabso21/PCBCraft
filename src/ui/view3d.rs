//! Interactive 3D view of the assembled board.
//!
//! The board is built from its real layers. Its top and bottom faces are painted into sharp
//! textures:
//! - solder mask;
//! - copper seen through the mask;
//! - pads in their mask openings;
//! - silkscreen lines and designators;
//! - drilled holes, cut right through.
//!
//! The edge shows the layer stack. Every part gets a body generated from its package
//! (engine::body3d). A lit shader adds a soft key light, sky light, reflections, baked
//! contact shadows and filmic tone mapping. The scene is cached and rebuilt only when the
//! design or a look option changes, so orbiting stays smooth.

use super::app::*;
use super::icons::Icon;
use super::kit::*;
use crate::engine::body3d::{self, Gen};
use crate::engine::geom::*;
use crate::engine::library::footprint_for;
use crate::engine::model::*;
use crate::engine::netlist::{fp_xform, PadInst};
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, MipmapFilterMode};
use macroquad::models::{Mesh, Vertex};
use macroquad::prelude::*;
use std::hash::{Hash, Hasher};

pub const MASKS: [(&str, [u8; 3]); 6] = [("Green", [22, 110, 64]), ("Black", [24, 26, 28]), ("Blue", [24, 70, 150]), ("Red", [150, 30, 36]), ("White", [228, 228, 222]), ("Purple", [90, 44, 130])];

/// Key light: from above, a little to the front and left (world space, towards the light).
const LIGHT: Vec3 = Vec3::new(-0.38, 1.0, 0.5);
/// Field of view of the perspective camera (degrees).
const FOV: f32 = 30.0;

const LIT_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying lowp vec4 v_col;
varying highp vec2 v_uv;
varying highp vec3 v_n;
varying highp vec3 v_wp;
varying highp float v_m;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    vec4 wp = Model * vec4(position, 1.0);
    v_wp = wp.xyz;
    v_n = normal.xyz;
    v_m = normal.w;
    v_uv = texcoord;
    v_col = color0 / 255.0;
    gl_Position = Projection * wp;
}
"#;

// Materials: board faces take their material from the texture's alpha (1 = mask or ink,
// 0.5 = metal pad, 0 = hole); bodies carry it in the vertex (roughness, +2 for metals).
const LIT_FS: &str = r#"#version 100
precision highp float;
varying lowp vec4 v_col;
varying highp vec2 v_uv;
varying highp vec3 v_n;
varying highp vec3 v_wp;
varying highp float v_m;
uniform sampler2D Texture;
uniform vec3 CamPos;
uniform vec3 LightDir;
uniform vec4 Tint;
uniform float Exposure;

vec3 toLin(vec3 c) { return pow(max(c, vec3(0.0)), vec3(2.2)); }
vec3 aces(vec3 x) { return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
vec3 sky(vec3 d, vec3 l) {
    float t = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 c = mix(vec3(0.16, 0.16, 0.17), vec3(0.92, 0.94, 0.97), smoothstep(0.32, 0.9, t));
    float box = smoothstep(0.80, 0.97, dot(d, l));
    return c + box * vec3(2.6);
}
void main() {
    vec4 tex = texture2D(Texture, v_uv);
    vec3 base;
    float metal;
    float rough;
    if (v_m < -0.5) {
        if (tex.a < 0.2) discard;
        base = tex.rgb * v_col.rgb;
        if (tex.a < 0.74) { metal = 1.0; rough = 0.3; } else { metal = 0.0; rough = 0.34; }
    } else {
        base = v_col.rgb * tex.rgb;
        metal = v_m > 1.5 ? 1.0 : 0.0;
        rough = clamp(v_m - 2.0 * metal, 0.05, 1.0);
    }
    vec3 albedo = toLin(base);
    vec3 n = normalize(v_n);
    vec3 v = normalize(CamPos - v_wp);
    if (dot(n, v) < 0.0) n = -n;
    vec3 l = normalize(LightDir);
    vec3 h = normalize(l + v);
    float ndl = max(dot(n, l), 0.0);
    float ndv = max(dot(n, v), 0.001);
    float ndh = max(dot(n, h), 0.0);
    float a = max(rough * rough, 0.02);
    float sp = min(2.0 / (a * a) - 2.0, 4096.0);
    float spec = pow(ndh, sp) * (sp + 8.0) / 25.0;
    vec3 f0 = mix(vec3(0.04), albedo, metal);
    vec3 fr = f0 + (max(vec3(1.0 - rough), f0) - f0) * pow(1.0 - ndv, 5.0);
    float up = n.y * sign(l.y);
    vec3 amb = mix(vec3(0.26, 0.25, 0.24), vec3(0.80, 0.82, 0.86), up * 0.5 + 0.5);
    vec3 key = vec3(1.0, 0.98, 0.95) * 1.4;
    float fill = 0.25 * ndv;
    vec3 diffuse = albedo * (1.0 - metal) * (amb * 0.6 + key * ndl + fill);
    vec3 r = reflect(-v, n);
    r.y *= sign(l.y);
    vec3 env = mix(sky(r, vec3(l.x, abs(l.y), l.z)), amb * 1.1, rough * 0.8);
    vec3 specular = fr * (env * (1.0 - 0.5 * rough) * mix(0.55, 1.0, metal) + key * spec * ndl);
    vec3 col = aces((diffuse + specular) * Exposure);
    col = pow(col, vec3(1.0 / 2.2));
    col = mix(col, Tint.rgb, Tint.a);
    gl_FragColor = vec4(col, 1.0);
}
"#;

const PAINT_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}
"#;

const PAINT_FS: &str = r#"#version 100
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}
"#;

/// GPU programs of the 3D view, made once.
pub struct Gfx3d {
    lit: Material,
    /// Paints colour and alpha as given (no blending): layers that replace what is below.
    paint: Material,
    /// Blends colour but keeps the alpha below: ink and shadows over a surface.
    paint_keep: Material,
}

impl Gfx3d {
    fn new() -> Option<Gfx3d> {
        let lit = load_material(
            ShaderSource::Glsl { vertex: LIT_VS, fragment: LIT_FS },
            MaterialParams {
                pipeline_params: PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, color_blend: None, ..Default::default() },
                uniforms: vec![UniformDesc::new("CamPos", UniformType::Float3), UniformDesc::new("LightDir", UniformType::Float3), UniformDesc::new("Tint", UniformType::Float4), UniformDesc::new("Exposure", UniformType::Float1)],
                textures: vec![],
            },
        )
        .map_err(|e| eprintln!("3D shader: {:?}", e))
        .ok()?;
        let paint = load_material(ShaderSource::Glsl { vertex: PAINT_VS, fragment: PAINT_FS }, MaterialParams { pipeline_params: PipelineParams { color_blend: None, ..Default::default() }, ..Default::default() }).ok()?;
        let blend = BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha));
        let keep = BlendState::new(Equation::Add, BlendFactor::Zero, BlendFactor::One);
        let paint_keep = load_material(ShaderSource::Glsl { vertex: PAINT_VS, fragment: PAINT_FS }, MaterialParams { pipeline_params: PipelineParams { color_blend: Some(blend), alpha_blend: Some(keep), ..Default::default() }, ..Default::default() }).ok()?;
        Some(Gfx3d { lit, paint, paint_keep })
    }
}

struct PartGfx {
    id: Id,
    bottom: bool,
    meshes: Vec<Mesh>,
    /// Centre of the body's top, for picking.
    top: Vec3,
    height: f32,
    designator: String,
}

/// What the 3D view shows for one part (listed in the panel).
pub struct PartNote {
    pub designator: String,
    pub what: String,
    pub body: bool,
}

/// The cached 3D scene of the current board.
pub struct Scene3d {
    key: u64,
    _top_rt: Option<RenderTarget>,
    _bot_rt: Option<RenderTarget>,
    top_face: Vec<Mesh>,
    bot_face: Vec<Mesh>,
    walls: Vec<Mesh>,
    parts: Vec<PartGfx>,
    ground: Option<Mesh>,
    pub notes: Vec<PartNote>,
    lo: Vec3,
    hi: Vec3,
    centre: Vec3,
    outline_key: u64,
}

/// Collects vertices into meshes small enough for one draw call.
struct Sink {
    out: Vec<Mesh>,
    v: Vec<Vertex>,
    i: Vec<u16>,
    tex: Option<Texture2D>,
}

impl Sink {
    fn new(tex: Option<Texture2D>) -> Sink {
        Sink { out: vec![], v: vec![], i: vec![], tex }
    }
    fn room(&mut self, nv: usize, ni: usize) {
        // macroquad's default draw-call buffers hold 10 000 vertices and 5 000 indices.
        if self.v.len() + nv > 9000 || self.i.len() + ni > 4800 {
            self.flush();
        }
    }
    fn flush(&mut self) {
        if !self.i.is_empty() {
            self.out.push(Mesh { vertices: std::mem::take(&mut self.v), indices: std::mem::take(&mut self.i), texture: self.tex.clone() });
        }
    }
    fn vert(p: Vec3, n: Vec3, m: f32, c: [u8; 3], uv: Vec2) -> Vertex {
        Vertex { position: p, uv, color: [c[0], c[1], c[2], 255], normal: vec4(n.x, n.y, n.z, m) }
    }
    fn tri(&mut self, a: Vertex, b: Vertex, c: Vertex) {
        self.room(3, 3);
        let k = self.v.len() as u16;
        self.v.extend_from_slice(&[a, b, c]);
        self.i.extend_from_slice(&[k, k + 1, k + 2]);
    }
    fn quad(&mut self, p: [Vec3; 4], n: Vec3, m: f32, c: [u8; 3]) {
        self.room(4, 6);
        let k = self.v.len() as u16;
        for q in p {
            self.v.push(Self::vert(q, n, m, c, Vec2::ZERO));
        }
        self.i.extend_from_slice(&[k, k + 1, k + 2, k, k + 2, k + 3]);
    }
    fn finish(mut self) -> Vec<Mesh> {
        self.flush();
        self.out
    }
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgba(c[0], c[1], c[2], 255)
}

fn mixc(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [(a[0] as f32 + (b[0] as f32 - a[0] as f32) * t) as u8, (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t) as u8, (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t) as u8]
}

fn scale(a: [u8; 3], k: f32) -> [u8; 3] {
    [(a[0] as f32 * k).min(255.0) as u8, (a[1] as f32 * k).min(255.0) as u8, (a[2] as f32 * k).min(255.0) as u8]
}

/// Readable text angle (degrees): text never reads upside down.
fn readable(a: f32) -> f32 {
    let mut a = a.rem_euclid(360.0);
    if a > 180.0 {
        a -= 360.0;
    }
    if a > 90.5 {
        a - 180.0
    } else if a <= -89.5 {
        a + 180.0
    } else {
        a
    }
}

fn convex_hull(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap().then(a.y.partial_cmp(&b.y).unwrap()));
    if p.len() < 3 {
        return p;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut lower: Vec<Vec2> = vec![];
    for q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *q) <= 0.0 {
            lower.pop();
        }
        lower.push(*q);
    }
    let mut upper: Vec<Vec2> = vec![];
    for q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *q) <= 0.0 {
            upper.pop();
        }
        upper.push(*q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Look settings that change the painted board.
#[derive(Hash)]
struct LookKey {
    rev: u64,
    mask: [u8; 3],
    silk_white: bool,
    finish: u8,
    silk: bool,
    copper: bool,
    dnp: bool,
    th: u32,
}

/// Everything the painter needs, gathered from the app before painting.
struct BoardData {
    outline: Vec<Pt>,
    th: f32,
    tracks: Vec<Track>,
    vias: Vec<Via>,
    pours: Vec<Pour>,
    pads: Vec<PadInst>,
    rules: DesignRules,
    /// (silk segments, designator text, position, angle, size, bottom)
    silk: Vec<(Vec<(Pt, Pt)>, String, Pt, f32, f32, bool)>,
    /// Body shadows: (outline on the board, height, bottom side)
    shadows: Vec<(Vec<Pt>, f32, bool)>,
    stack_z: Vec<f32>,
}

impl App {
    fn look_key(&self) -> u64 {
        let k = LookKey { rev: self.rev, mask: self.doc.board.mask_color, silk_white: self.d3.silk_white, finish: self.d3.finish, silk: self.d3.silk, copper: self.d3.copper, dnp: self.d3.dnp, th: (self.doc.board.thickness * 1000.0) as u32 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        k.hash(&mut h);
        h.finish()
    }

    /// Build the board faces, edge and part bodies (only when something changed).
    fn ensure_scene(&mut self) {
        let key = self.look_key();
        if self.d3.scene.as_ref().map(|s| s.key == key).unwrap_or(false) {
            return;
        }
        if self.d3.gfx.is_none() {
            self.d3.gfx = Gfx3d::new().map(Box::new);
        }
        let Some(gfx) = self.d3.gfx.take() else { return };
        let scene = self.build_scene(key, &gfx);
        self.d3.gfx = Some(gfx);
        let fit = self.d3.scene.as_ref().map(|s| s.outline_key != scene.outline_key).unwrap_or(true);
        self.d3.scene = Some(Box::new(scene));
        if fit {
            self.fit_3d();
        }
    }

    pub fn fit_3d(&mut self) {
        let Some(s) = &self.d3.scene else { return };
        let r = ((s.hi - s.lo) * vec3(1.0, 1.0, 1.0)).length() * 0.5;
        self.d3.dist = (r / (FOV.to_radians() / 2.0).sin() * 0.98).clamp(5.0, 2000.0);
        self.d3.pan = Vec3::ZERO;
    }

    fn board_data(&self) -> BoardData {
        let b = &self.doc.board;
        let th = b.thickness;
        let mut silk = vec![];
        let mut shadows = vec![];
        let _ = &mut shadows;
        for c in self.doc.components.iter() {
            let Some(pl) = &c.pcb else { continue };
            let Some(part) = self.part(&c.part) else { continue };
            let Some(fp) = footprint_for(part, &c.footprint) else { continue };
            let segs: Vec<(Pt, Pt)> = fp.silk.iter().map(|(a, b)| (fp_xform(pl, *a), fp_xform(pl, *b))).collect();
            let (pos, ang, size) = match &pl.label {
                Some(l) => (fp_xform(pl, l.pos), l.angle + pl.rot as f32 * 90.0, l.size),
                None => {
                    let off = pt(0.0, -(fp.court.y + 0.7));
                    (fp_xform(pl, off), pl.rot as f32 * 90.0, 1.0)
                }
            };
            let des = if c.designator.contains('?') || part.power_port { String::new() } else { c.designator.clone() };
            silk.push((segs, des, pos, ang, size, pl.bottom));
        }
        // Copper layer heights for the board edge (fractions of the thickness from the top).
        let mut stack_z = vec![];
        if b.copper_layers > 2 {
            let total: f32 = b.stack.iter().map(|l| l.dielectric_mm).sum::<f32>().max(0.1);
            let mut acc = 0.0;
            for l in b.stack.iter().take(b.stack.len().saturating_sub(1)) {
                acc += l.dielectric_mm;
                if acc < total - 1e-3 {
                    stack_z.push(acc / total);
                }
            }
        }
        BoardData {
            outline: b.outline.clone(),
            th,
            tracks: b.tracks.clone(),
            vias: b.vias.clone(),
            pours: b.pours.clone(),
            pads: self.d.cu().pads.clone(),
            rules: self.doc.rules.clone(),
            silk,
            shadows,
            stack_z,
        }
    }

    fn build_scene(&mut self, key: u64, gfx: &Gfx3d) -> Scene3d {
        let mut data = self.board_data();
        let th = data.th;
        let bb = self.doc.board.outline_box();
        let bb = if bb.is_empty() { Bx::around(pt(0.0, 0.0), pt(20.0, 15.0)) } else { bb };
        let mut okh = std::collections::hash_map::DefaultHasher::new();
        ((bb.min.x * 10.0) as i32, (bb.min.y * 10.0) as i32, (bb.max.x * 10.0) as i32, (bb.max.y * 10.0) as i32).hash(&mut okh);
        let outline_key = okh.finish();

        // ---- part bodies
        let mut parts = vec![];
        let mut notes = vec![];
        let mut lo = vec3(bb.min.x, -th * 0.0, bb.min.y);
        let mut hi = vec3(bb.max.x, th, bb.max.y);
        let comps: Vec<Component> = self.doc.components.iter().filter(|c| c.pcb.is_some() && c.unit_of.is_none()).cloned().collect();
        for c in &comps {
            let pl = c.pcb.as_ref().unwrap();
            let Some(part) = self.part(&c.part).cloned() else { continue };
            let Some(fp) = footprint_for(&part, &c.footprint) else { continue };
            if part.power_port {
                continue;
            }
            let dnp = c.fields.get("DNP").map(|v| v == "yes").unwrap_or(false);
            let inp = body3d::Input { fp: &fp, designator: &c.designator, value: &c.value, hint: if part.custom { None } else { part.model.as_ref() }, board_thickness: th };
            match body3d::generate(&inp) {
                Gen::PadsOnly(why) => notes.push(PartNote { designator: c.designator.clone(), what: why.to_string(), body: false }),
                Gen::Body(body) => {
                    if dnp && !self.d3.dnp {
                        notes.push(PartNote { designator: c.designator.clone(), what: format!("Not fitted (DNP): {}", body.family), body: false });
                        continue;
                    }
                    notes.push(PartNote { designator: c.designator.clone(), what: body.family.clone(), body: true });
                    // Contact shadow under the body, painted into the board face.
                    let corners = [vec2(body.lo.x, body.lo.y), vec2(body.hi.x, body.lo.y), vec2(body.hi.x, body.hi.y), vec2(body.lo.x, body.hi.y)];
                    let shadow: Vec<Pt> = corners.iter().map(|q| fp_xform(pl, pt(q.x, q.y))).collect();
                    data.shadows.push((shadow, body.height, pl.bottom));
                    let mut sink = Sink::new(None);
                    let xf = |p: Vec3| -> Vec3 {
                        let q = fp_xform(pl, pt(p.x, p.y));
                        vec3(q.x, if pl.bottom { -p.z } else { th + p.z }, q.y)
                    };
                    let xn = |n: Vec3| -> Vec3 {
                        let l = if pl.bottom { pt(-n.x, n.y) } else { pt(n.x, n.y) };
                        let q = l.rot(pl.rot);
                        vec3(q.x, if pl.bottom { -n.z } else { n.z }, q.y)
                    };
                    let tint = dnp;
                    for t in body.mesh.i.chunks(3) {
                        let mk = |i: u32| {
                            let v = &body.mesh.v[i as usize];
                            let col = if tint { mixc(v.c, [235, 235, 235], 0.6) } else { v.c };
                            Sink::vert(xf(v.p), xn(v.n), v.m, col, Vec2::ZERO)
                        };
                        sink.tri(mk(t[0]), mk(t[1]), mk(t[2]));
                    }
                    let (mlo, mhi) = body.mesh.bounds();
                    for p in [xf(mlo), xf(mhi)] {
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    let cpos = fp_xform(pl, pt((body.lo.x + body.hi.x) / 2.0, (body.lo.y + body.hi.y) / 2.0));
                    parts.push(PartGfx { id: c.id, bottom: pl.bottom, meshes: sink.finish(), top: vec3(cpos.x, if pl.bottom { -body.height } else { th + body.height }, cpos.y), height: body.height, designator: c.designator.clone() });
                }
            }
        }
        if std::env::var("CADCRAFT_DEBUG").is_ok() {
            for c in &comps {
                let fp = self.part(&c.part).and_then(|p| footprint_for(p, &c.footprint)).map(|f| f.name).unwrap_or_default();
                let n = notes.iter().find(|n| n.designator == c.designator).map(|n| n.what.clone()).unwrap_or_default();
                eprintln!("3d {:6} {:50} -> {}", c.designator, fp, n);
            }
        }
        lo = lo.min(vec3(bb.min.x, 0.0, bb.min.y));
        hi = hi.max(vec3(bb.max.x, th, bb.max.y));

        // ---- painted faces
        let margin = 0.5;
        let x0 = bb.min.x - margin;
        let y0 = bb.min.y - margin;
        let w = bb.w() + 2.0 * margin;
        let h = bb.h() + 2.0 * margin;
        let ppm = (4096.0 / w.max(h)).min(48.0);
        let (tw, tt) = ((w * ppm).ceil().max(8.0) as u32, (h * ppm).ceil().max(8.0) as u32);
        let top_rt = render_target(tw, tt);
        let bot_rt = render_target(tw, tt);
        self.paint_face(&top_rt, &data, gfx, true, x0, y0, w, h, ppm);
        self.paint_face(&bot_rt, &data, gfx, false, x0, y0, w, h, ppm);
        set_default_camera();
        for rt in [&top_rt, &bot_rt] {
            let id = rt.texture.raw_miniquad_id();
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.texture_generate_mipmaps(id);
            ctx.texture_set_min_filter(id, FilterMode::Linear, MipmapFilterMode::Linear);
            ctx.texture_set_mag_filter(id, FilterMode::Linear);
        }
        let poly = if data.outline.len() >= 3 { data.outline.clone() } else { bb.corners().to_vec() };
        let tris = triangulate(&poly);
        let uv = |p: Pt| vec2((p.x - x0) / w, (p.y - y0) / h);
        let face = |tex: &Texture2D, y: f32, ny: f32| -> Vec<Mesh> {
            let mut s = Sink::new(Some(tex.clone()));
            for t in &tris {
                let v = |i: usize| Sink::vert(vec3(poly[i].x, y, poly[i].y), vec3(0.0, ny, 0.0), -1.0, [255, 255, 255], uv(poly[i]));
                s.tri(v(t[0]), v(t[1]), v(t[2]));
            }
            s.finish()
        };
        let top_face = face(&top_rt.texture, th, 1.0);
        let bot_face = face(&bot_rt.texture, 0.0, -1.0);

        // ---- board edge (layer stack) and hole walls
        let mask = self.mask_render();
        let fr4: [u8; 3] = [62, 44, 26];
        let cu: [u8; 3] = [120, 90, 50];
        let mut s = Sink::new(None);
        let mt = 0.03f32.min(th * 0.05);
        let ct = 0.02f32.min(th * 0.05);
        let mut bands: Vec<(f32, f32, [u8; 3], f32)> = vec![(0.0, mt, mask, 0.35), (mt, mt + ct, cu, 0.5), (mt + ct, th - mt - ct, fr4, 0.75), (th - mt - ct, th - mt, cu, 0.5), (th - mt, th, mask, 0.35)];
        for z in &data.stack_z {
            let y = th - z * th;
            bands.push((y - ct / 2.0, y + ct / 2.0, cu, 0.5));
        }
        let n = poly.len();
        let ccw = poly_area(&poly) > 0.0;
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            let d = b - a;
            let l = d.len().max(1e-6);
            let nn = if ccw { pt(d.y / l, -d.x / l) } else { pt(-d.y / l, d.x / l) };
            for (z0, z1, col, m) in &bands {
                let off = if *col == cu { 0.002 } else { 0.0 };
                let (a2, b2) = (a + nn * off, b + nn * off);
                s.quad([vec3(a2.x, *z0, a2.y), vec3(b2.x, *z0, b2.y), vec3(b2.x, *z1, b2.y), vec3(a2.x, *z1, a2.y)], vec3(nn.x, 0.0, nn.y), *m, *col);
            }
        }
        let plated: [u8; 3] = if self.d3.finish == 1 { [196, 198, 202] } else { [222, 180, 96] };
        let mut holes: Vec<(Pt, f32, bool)> = data.pads.iter().filter(|p| p.drill > 0.0).map(|p| (p.pos, p.drill / 2.0, p.size.x.min(p.size.y) > p.drill + 0.01)).collect();
        holes.extend(data.vias.iter().map(|v| (v.pos, v.drill / 2.0, true)));
        for (c, r, pth) in holes {
            let seg = if r < 0.3 { 10 } else if r < 1.0 { 20 } else { 36 };
            for k in 0..seg {
                let a0 = k as f32 / seg as f32 * std::f32::consts::TAU;
                let a1 = (k + 1) as f32 / seg as f32 * std::f32::consts::TAU;
                let p0 = c + pt(a0.cos(), a0.sin()) * r;
                let p1 = c + pt(a1.cos(), a1.sin()) * r;
                let am = (a0 + a1) / 2.0;
                s.quad([vec3(p0.x, 0.0, p0.y), vec3(p1.x, 0.0, p1.y), vec3(p1.x, th, p1.y), vec3(p0.x, th, p0.y)], vec3(-am.cos(), 0.0, -am.sin()), if pth { 2.35 } else { 0.8 }, if pth { plated } else { fr4 });
            }
        }
        let walls = s.finish();

        // ---- soft shadow on an invisible floor under the board
        let size = (bb.w().max(bb.h())).max(10.0);
        let floor = lo.y - 0.12 * size;
        let ground = self.ground_mesh(&poly, bb, floor, size);
        let centre = vec3(bb.center().x, th / 2.0, bb.center().y);
        Scene3d { key, _top_rt: Some(top_rt), _bot_rt: Some(bot_rt), top_face, bot_face, walls, parts, ground, notes, lo, hi, centre, outline_key }
    }

    /// The solder mask colour as rendered (a deeper shade, as real mask over FR-4 looks).
    fn mask_render(&self) -> [u8; 3] {
        let m = self.doc.board.mask_color;
        if m == MASKS[0].1 {
            [22, 34, 18]
        } else if m[0] > 200 && m[1] > 200 {
            m
        } else {
            scale(m, 0.5)
        }
    }

    fn ground_mesh(&self, poly: &[Pt], bb: Bx, floor: f32, size: f32) -> Option<Mesh> {
        const N: usize = 160;
        let m = 0.35 * size + 4.0;
        let soft = 0.07 * size + 1.5;
        // Shift the shadow away from the light.
        let shift = pt(-LIGHT.x, -LIGHT.z) * (0.06 * size / LIGHT.y);
        let (x0, y0) = (bb.min.x - m + shift.x, bb.min.y - m + shift.y);
        let (w, h) = (bb.w() + 2.0 * m, bb.h() + 2.0 * m);
        let mut bytes = vec![0u8; N * N * 4];
        for j in 0..N {
            for i in 0..N {
                let p = pt(x0 + (i as f32 + 0.5) / N as f32 * w, y0 + (j as f32 + 0.5) / N as f32 * h) - shift;
                let mut d = f32::MAX;
                for k in 0..poly.len() {
                    d = d.min(dist_pt_seg(p, poly[k], poly[(k + 1) % poly.len()]));
                }
                let sd = if point_in_poly(p, poly) { -d } else { d };
                let t = ((sd + soft) / (2.5 * soft)).clamp(0.0, 1.0);
                let a = (1.0 - t * t * (3.0 - 2.0 * t)) * 0.38;
                bytes[(j * N + i) * 4 + 3] = (a * 255.0) as u8;
            }
        }
        let tex = Texture2D::from_rgba8(N as u16, N as u16, &bytes);
        tex.set_filter(FilterMode::Linear);
        let v = |x: f32, z: f32, u: f32, vv: f32| Vertex { position: vec3(x, floor, z), uv: vec2(u, vv), color: [255, 255, 255, 255], normal: vec4(0.0, 1.0, 0.0, 0.0) };
        Some(Mesh { vertices: vec![v(x0, y0, 0.0, 0.0), v(x0 + w, y0, 1.0, 0.0), v(x0 + w, y0 + h, 1.0, 1.0), v(x0, y0 + h, 0.0, 1.0)], indices: vec![0, 1, 2, 0, 2, 3], texture: Some(tex) })
    }

    /// Paint one face of the board into a texture (board coordinates in mm).
    #[allow(clippy::too_many_arguments)]
    fn paint_face(&self, rt: &RenderTarget, d: &BoardData, gfx: &Gfx3d, top: bool, x0: f32, y0: f32, w: f32, h: f32, ppm: f32) {
        set_camera(&Camera2D { target: vec2(x0 + w / 2.0, y0 + h / 2.0), zoom: vec2(2.0 / w, 2.0 / h), render_target: Some(rt.clone()), ..Default::default() });
        let mask = self.mask_render();
        clear_background(rgb(mask));
        let layer = if top { Layer::TopCu } else { Layer::BotCu };
        let copper = mixc(mask, [150, 150, 70], 0.16);
        let copper = scale(copper, 1.3);
        let pad_col: [u8; 3] = if self.d3.finish == 1 { [206, 208, 212] } else { [226, 184, 92] };
        let silk: [u8; 3] = if self.d3.silk_white && !(mask[0] > 200 && mask[1] > 200) { [238, 238, 232] } else { [24, 24, 24] };
        let px = 1.0 / ppm;
        let fill = |poly: &[Pt], c: Color| {
            if poly.len() < 3 {
                return;
            }
            for t in triangulate(poly) {
                draw_triangle(vec2(poly[t[0]].x, poly[t[0]].y), vec2(poly[t[1]].x, poly[t[1]].y), vec2(poly[t[2]].x, poly[t[2]].y), c);
            }
        };
        let disc = |c: Pt, r: f32, col: Color| {
            let sides = ((r * ppm * 0.8) as usize).clamp(12, 64) as u8;
            draw_poly(c.x, c.y, sides, r, 0.0, col);
        };
        let line = |a: Pt, b: Pt, wd: f32, col: Color| {
            draw_line(a.x, a.y, b.x, b.y, wd.max(px), col);
            disc(a, wd / 2.0, col);
            disc(b, wd / 2.0, col);
        };
        let pad_shape = |p: &PadInst, grow: f32, col: Color| {
            if p.shape == PadShape::Round || (p.shape == PadShape::Oval && (p.size.x - p.size.y).abs() < 1e-3) {
                disc(p.pos, p.size.x.min(p.size.y) / 2.0 + grow, col);
            } else {
                fill(&p.outline(grow), col);
            }
        };
        gl_use_material(&gfx.paint);
        // Copper under the mask: fills with their clearance gaps, then tracks, pads and vias.
        if self.d3.copper {
            let cc = rgb(copper);
            let mc = rgb(mask);
            for po in d.pours.iter().filter(|p| p.layer == layer) {
                fill(&po.poly, cc);
                for p in d.pads.iter().filter(|p| p.on(layer) && p.net != po.net) {
                    pad_shape(p, d.rules.clearance_for(&p.net, &po.net), mc);
                }
                for t in d.tracks.iter().filter(|t| t.layer == layer && t.net != po.net) {
                    line(t.a, t.b, t.width + 2.0 * d.rules.clearance_for(&t.net, &po.net), mc);
                }
                for v in d.vias.iter().filter(|v| v.net != po.net) {
                    disc(v.pos, v.dia / 2.0 + d.rules.clearance_for(&v.net, &po.net), mc);
                }
            }
            for t in d.tracks.iter().filter(|t| t.layer == layer) {
                line(t.a, t.b, t.width, cc);
            }
            for v in &d.vias {
                disc(v.pos, v.dia / 2.0, cc);
            }
        }
        // Silkscreen lines.
        if self.d3.silk {
            for (segs, _, _, _, _, bottom) in &d.silk {
                if *bottom == top {
                    continue;
                }
                for (a, b) in segs {
                    line(*a, *b, 0.15, rgb(silk));
                }
            }
        }
        // Designators (blended ink over the mask).
        if self.d3.silk {
            gl_use_material(&gfx.paint_keep);
            let font = self.ui.fonts.bold.as_ref().or(self.ui.fonts.ui.as_ref());
            for (_, text, pos, ang, size, bottom) in &d.silk {
                if *bottom == top || text.is_empty() {
                    continue;
                }
                let em = size / 0.72;
                let fs = ((em * ppm).round() as u16).clamp(8, 180);
                let fscale = em / fs as f32;
                let dims = measure_text(text, font, fs, fscale);
                let a = readable(*ang).to_radians();
                let mirror = if *bottom { -1.0 } else { 1.0 };
                let m = Mat4::from_translation(vec3(pos.x, pos.y, 0.0)) * Mat4::from_rotation_z(-a * mirror) * Mat4::from_scale(vec3(mirror, 1.0, 1.0));
                let gl = unsafe { get_internal_gl() }.quad_gl;
                gl.push_model_matrix(m);
                draw_text_ex(text, -dims.width / 2.0, size / 2.0, TextParams { font, font_size: fs, font_scale: fscale, color: rgb(silk), ..Default::default() });
                let gl = unsafe { get_internal_gl() }.quad_gl;
                gl.pop_model_matrix();
            }
            gl_use_material(&gfx.paint);
        }
        // Pads in their mask openings (metal: alpha 0.5).
        let ring = scale(mask, 0.55);
        for p in d.pads.iter().filter(|p| p.on(layer)) {
            pad_shape(p, 0.05, rgb(ring));
            let c = pad_col;
            pad_shape(p, 0.0, Color::from_rgba(c[0], c[1], c[2], 128));
        }
        // Contact shadows under the parts (darken, keep the material).
        gl_use_material(&gfx.paint_keep);
        let ls = if top { LIGHT } else { vec3(LIGHT.x, -LIGHT.y, LIGHT.z) };
        for (poly, hgt, bottom) in &d.shadows {
            if *bottom == top {
                continue;
            }
            let shift = pt(-ls.x, -ls.z) * (hgt * 0.35 / ls.y.abs());
            let mut pts: Vec<Vec2> = poly.iter().map(|p| vec2(p.x, p.y)).collect();
            pts.extend(poly.iter().map(|p| vec2(p.x + shift.x, p.y + shift.y)));
            let hull = convex_hull(pts);
            let cen = hull.iter().fold(Vec2::ZERO, |a, b| a + *b) / hull.len().max(1) as f32;
            let soft = (hgt * 0.22).clamp(0.15, 1.4);
            let steps = 6;
            for k in 0..steps {
                let g = soft * (1.0 - k as f32 / steps as f32);
                let grown: Vec<Pt> = hull
                    .iter()
                    .map(|p| {
                        let dv = (*p - cen).normalize_or_zero();
                        let q = *p + dv * g;
                        pt(q.x, q.y)
                    })
                    .collect();
                fill(&grown, Color::new(0.0, 0.0, 0.0, 0.085));
            }
        }
        // Drilled holes go right through (alpha 0 = cut away).
        gl_use_material(&gfx.paint);
        let hole = Color::new(0.0, 0.0, 0.0, 0.0);
        for p in d.pads.iter().filter(|p| p.drill > 0.0) {
            disc(p.pos, p.drill / 2.0, hole);
        }
        for v in &d.vias {
            disc(v.pos, v.drill / 2.0, hole);
        }
        gl_use_default_material();
    }

    fn cam3d(&self, vp: Rect, aspect: f32) -> Camera3D {
        let centre = self.d3.scene.as_ref().map(|s| s.centre).unwrap_or(Vec3::ZERO) + self.d3.pan;
        let d = self.d3.dist;
        let dir = vec3(self.d3.pitch.cos() * self.d3.yaw.sin(), self.d3.pitch.sin(), self.d3.pitch.cos() * self.d3.yaw.cos());
        let pos = centre + dir * d;
        // Straight down or up: keep the board's back edge at the top of the screen (the
        // bottom view then reads mirrored left-to-right, as when you turn the board over).
        let up = if self.d3.pitch.abs() > 1.45 { vec3(-self.d3.yaw.sin(), 0.0, -self.d3.yaw.cos()) } else { vec3(0.0, 1.0, 0.0) };
        Camera3D {
            position: pos,
            target: centre,
            up,
            fovy: if self.d3.ortho { 2.0 * d * (FOV.to_radians() / 2.0).tan() } else { FOV.to_radians() },
            projection: if self.d3.ortho { Projection::Orthographics } else { Projection::Perspective },
            aspect: Some(aspect),
            viewport: if vp.w > 0.0 { Some((vp.x as i32, (screen_height() - vp.y - vp.h) as i32, vp.w as i32, vp.h as i32)) } else { None },
            z_near: (d * 0.02).max(0.05),
            z_far: d * 6.0 + 500.0,
            render_target: None,
        }
    }

    fn project(&self, cam: &Camera3D, vp: Rect, p: Vec3) -> Option<Vec2> {
        let c = cam.matrix() * vec4(p.x, p.y, p.z, 1.0);
        if c.w <= 0.0 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(vec2(vp.x + (n.x + 1.0) / 2.0 * vp.w, vp.y + (1.0 - n.y) / 2.0 * vp.h))
    }

    fn bg_colors(&self) -> (Color, Color) {
        if self.d3.bg == 1 {
            (hex(0x2B3038), hex(0x101215))
        } else {
            (hex(0xF7F8F9), hex(0xD5D9DD))
        }
    }

    /// Draw the cached scene with the given camera (screen or an export render target).
    fn draw_scene(&self, cam: &Camera3D, transparent: bool) {
        let (Some(s), Some(gfx)) = (&self.d3.scene, &self.d3.gfx) else { return };
        set_camera(cam);
        let below = cam.position.y < s.centre.y;
        let light = if below { vec3(LIGHT.x, -LIGHT.y, LIGHT.z) } else { LIGHT }.normalize();
        // Floor shadow first (blended, under everything).
        if let Some(g) = &s.ground {
            if !below && !(transparent && self.d3.bg == 1) {
                gl_use_default_material();
                draw_mesh(g);
            }
        }
        gl_use_material(&gfx.lit);
        gfx.lit.set_uniform("CamPos", cam.position);
        gfx.lit.set_uniform("LightDir", light);
        gfx.lit.set_uniform("Tint", vec4(0.0, 0.0, 0.0, 0.0));
        gfx.lit.set_uniform("Exposure", if self.d3.bg == 1 { 1.0f32 } else { 1.05f32 });
        for m in s.top_face.iter().chain(s.bot_face.iter()).chain(s.walls.iter()) {
            draw_mesh(m);
        }
        if self.d3.parts {
            let ex = self.d3.explode * 10.0;
            let accent = self.ui.t.accent;
            for p in &s.parts {
                if (p.bottom && !self.d3.bottom) || (!p.bottom && !self.d3.top) {
                    continue;
                }
                let hot = self.d3.hover == Some(p.id) || self.sel.contains(&Sel::Comp(p.id));
                if hot {
                    gfx.lit.set_uniform("Tint", vec4(accent.r, accent.g, accent.b, 0.35));
                }
                // Parts share draw calls unless they are lifted apart (exploded view).
                let lift = if p.bottom { -ex } else { ex };
                if lift != 0.0 {
                    let gl = unsafe { get_internal_gl() }.quad_gl;
                    gl.push_model_matrix(Mat4::from_translation(vec3(0.0, lift, 0.0)));
                }
                for m in &p.meshes {
                    draw_mesh(m);
                }
                if lift != 0.0 {
                    let gl = unsafe { get_internal_gl() }.quad_gl;
                    gl.pop_model_matrix();
                }
                if hot {
                    gfx.lit.set_uniform("Tint", vec4(0.0, 0.0, 0.0, 0.0));
                }
            }
        }
        gl_use_default_material();
    }

    /// Save the current view as a PNG (rendered at twice the size and scaled down for smooth edges).
    pub fn export_3d_png(&mut self, w: u32, h: u32) {
        self.ensure_scene();
        let ss = if w * 2 <= 4096 && h * 2 <= 4096 { 2 } else { 1 };
        let (rw, rh) = (w * ss, h * ss);
        let rt = render_target_ex(rw, rh, RenderTargetParams { sample_count: 1, depth: true });
        let mut cam = self.cam3d(Rect::new(0.0, 0.0, 0.0, 0.0), w as f32 / h as f32);
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        let transparent = self.d3.transparent;
        if transparent {
            clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        } else {
            clear_background(self.bg_colors().0);
            // Background gradient as a big quad behind the board.
            set_camera(&Camera2D { target: vec2(0.5, 0.5), zoom: vec2(2.0, 2.0), render_target: Some(rt.clone()), ..Default::default() });
            let (a, b) = self.bg_colors();
            for i in 0..32 {
                let f = i as f32 / 32.0;
                draw_rectangle(0.0, f, 1.0, 1.0 / 32.0 + 0.001, mix(b, a, f));
            }
        }
        self.draw_scene(&cam, transparent);
        set_default_camera();
        let img = rt.texture.get_texture_data();
        let mut out = Image::gen_image_color(w as u16, h as u16, BLANK);
        let src = &img.bytes;
        for y in 0..h as usize {
            for x in 0..w as usize {
                let mut acc = [0u32; 4];
                for dy in 0..ss as usize {
                    for dx in 0..ss as usize {
                        // A 3D camera drawing into a texture already stores rows top-down.
                        let sy = y * ss as usize + dy;
                        let k = (sy * rw as usize + x * ss as usize + dx) * 4;
                        for c in 0..4 {
                            acc[c] += src[k + c] as u32;
                        }
                    }
                }
                let n = (ss * ss) as u32;
                let k = (y * w as usize + x) * 4;
                for c in 0..4 {
                    out.bytes[k + c] = (acc[c] / n) as u8;
                }
            }
        }
        let dir = std::env::var("CADCRAFT_EXPORT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| self.out_dir());
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("{} - 3D {}x{}.png", crate::engine::storage::safe_name(&self.doc.name), w, h);
        let path = dir.join(&name);
        out.export_png(&path.to_string_lossy());
        if path.exists() {
            self.toast(&format!("Saved {} in {}", name, dir.display()), self.ui.t.ok);
        } else {
            self.toast(&format!("Could not save {}", name), self.ui.t.error);
        }
    }

    pub fn draw_3d(&mut self) {
        let t = self.ui.t;
        let panel_w = 300.0;
        let vp = Rect::new(self.canvas.x, self.canvas.y, self.canvas.w - panel_w, self.canvas.h);
        let pr = Rect::new(vp.x + vp.w, vp.y, panel_w, vp.h);
        self.ensure_scene();
        // Background
        let (top, bot) = self.bg_colors();
        for i in 0..32 {
            let f = i as f32 / 32.0;
            draw_rectangle(vp.x, vp.y + vp.h * f, vp.w, vp.h / 32.0 + 1.0, mix(top, bot, f));
        }
        // Input: left drag orbits, right or middle drag pans, wheel zooms.
        let inp = self.ui.inp.clone();
        let inside = vp.contains(inp.mouse) && self.ui.free();
        if inside && inp.pressed[0] {
            self.d3.drag = Some((inp.mouse, self.d3.yaw, self.d3.pitch));
        }
        if let Some((m0, y0, p0)) = self.d3.drag {
            if inp.down[0] {
                let d = inp.mouse - m0;
                self.d3.yaw = y0 - d.x * 0.008;
                self.d3.pitch = (p0 + d.y * 0.008).clamp(-1.55, 1.55);
            } else {
                self.d3.drag = None;
            }
        }
        if inside && (inp.pressed[1] || inp.pressed[2]) {
            self.d3.pan_drag = Some((inp.mouse, self.d3.pan));
        }
        if let Some((m0, p0)) = self.d3.pan_drag {
            if inp.down[1] || inp.down[2] {
                let d = inp.mouse - m0;
                let k = self.d3.dist * 2.0 * (FOV.to_radians() / 2.0).tan() / vp.h.max(1.0);
                let right = vec3(self.d3.yaw.cos(), 0.0, -self.d3.yaw.sin());
                let upv = vec3(-self.d3.pitch.sin() * self.d3.yaw.sin(), self.d3.pitch.cos(), -self.d3.pitch.sin() * self.d3.yaw.cos());
                self.d3.pan = p0 - right * d.x * k + upv * d.y * k;
            } else {
                self.d3.pan_drag = None;
            }
        }
        if inside && inp.wheel != 0.0 {
            self.d3.dist = (self.d3.dist * if inp.wheel > 0.0 { 0.88 } else { 1.12 }).clamp(3.0, 3000.0);
        }
        let cam = self.cam3d(vp, vp.w / vp.h.max(1.0));
        self.draw_scene(&cam, false);
        set_default_camera();
        // Hover picking by the projected top of each body.
        self.d3.hover = None;
        let (th, picks): (f32, Vec<(Id, Vec3, f32, String)>) = match &self.d3.scene {
            Some(s) => (self.doc.board.thickness, s.parts.iter().filter(|p| (p.bottom && self.d3.bottom) || (!p.bottom && self.d3.top)).map(|p| (p.id, p.top, p.height, p.designator.clone())).collect()),
            None => (self.doc.board.thickness, vec![]),
        };
        let _ = th;
        if inside && self.d3.drag.is_none() && self.d3.parts {
            let mut best = 22.0;
            let ex = self.d3.explode * 10.0;
            for (id, top, _, _) in &picks {
                let lift = if top.y < 0.0 { -ex } else { ex };
                if let Some(s) = self.project(&cam, vp, *top + vec3(0.0, lift, 0.0)) {
                    let d = (s - inp.mouse).length();
                    if d < best {
                        best = d;
                        self.d3.hover = Some(*id);
                    }
                }
            }
            if let Some(id) = self.d3.hover {
                if let Some(c) = self.doc.comp(id) {
                    let h = picks.iter().find(|x| x.0 == id).map(|x| x.2).unwrap_or(0.0);
                    let fam = self.d3.scene.as_ref().and_then(|s| s.notes.iter().find(|n| n.designator == c.designator).map(|n| n.what.clone())).unwrap_or_default();
                    self.ui.tooltip(&format!("3d{}", id), &format!("{} · {}", c.designator, c.value), &format!("{}\nHeight above board: {:.1} mm. Generated body (no 3D model file). Click to select.", fam, h), "");
                    if inp.pressed[0] {
                        self.sel = vec![Sel::Comp(id)];
                    }
                }
            }
        }
        let hint = if self.d3.bg == 1 { t.text3 } else { hex(0x5A636D) };
        self.ui.text("Drag to orbit · right-drag to pan · scroll to zoom", vp.x + 14.0, vp.y + vp.h - 16.0, 12.0, hint);
        self.draw_3d_panel(pr);
    }

    fn draw_3d_panel(&mut self, pr: Rect) {
        let t = self.ui.t;
        let inp = self.ui.inp.clone();
        self.ui.rect(pr, t.panel);
        self.ui.vline(pr.x + 0.5, pr.y, pr.y + pr.h, t.line);
        let x = pr.x + 16.0;
        let w = pr.w - 32.0;
        let mut y = pr.y + 14.0;
        self.ui.text_b("3D view", x, y + 6.0, 16.0, t.text);
        y += 26.0;
        self.ui.section(x, y, w, "Solder mask");
        y += 12.0;
        for (i, (name, c)) in MASKS.iter().enumerate() {
            let b = Rect::new(x + (i % 3) as f32 * (w / 3.0), y + (i / 3) as f32 * 30.0, w / 3.0 - 6.0, 26.0);
            let on = self.doc.board.mask_color == *c;
            self.ui.rrect(b, 6.0, if on { t.raised } else { t.panel2 });
            self.ui.rrect_line(b, 6.0, 1.0, if on { t.accent } else { t.line });
            draw_circle(b.x + 13.0, b.y + 13.0, 6.0, rgb(*c));
            self.ui.text(name, b.x + 24.0, b.y + 13.0, 12.0, t.text);
            if self.ui.clicked(b) {
                self.d3.mask = i;
                let col = *c;
                self.edit("Change board colour", |a| a.doc.board.mask_color = col);
            }
        }
        y += 66.0;
        let half = (w - 8.0) / 2.0;
        self.ui.text("Silkscreen", x, y + 4.0, 11.0, t.text3);
        self.ui.text("Pad finish", x + half + 8.0, y + 4.0, 11.0, t.text3);
        y += 12.0;
        if let Some(k) = self.ui.segmented(Rect::new(x, y, half, 26.0), &["White", "Black"], if self.d3.silk_white { 0 } else { 1 }) {
            self.d3.silk_white = k == 0;
        }
        if let Some(k) = self.ui.segmented(Rect::new(x + half + 8.0, y, half, 26.0), &["ENIG", "HASL"], self.d3.finish as usize) {
            self.d3.finish = k as u8;
        }
        y += 34.0;
        self.ui.text("Background", x, y + 4.0, 11.0, t.text3);
        self.ui.text("Camera", x + half + 8.0, y + 4.0, 11.0, t.text3);
        y += 12.0;
        if let Some(k) = self.ui.segmented(Rect::new(x, y, half, 26.0), &["Light", "Dark"], self.d3.bg as usize) {
            self.d3.bg = k as u8;
        }
        if let Some(k) = self.ui.segmented(Rect::new(x + half + 8.0, y, half, 26.0), &["Persp.", "Flat"], if self.d3.ortho { 1 } else { 0 }) {
            self.d3.ortho = k == 1;
        }
        y += 38.0;
        self.ui.section(x, y, w, "Show");
        y += 8.0;
        let items: [(&str, u8); 6] = [("Components", 0), ("Silkscreen", 1), ("Top side", 2), ("Bottom side", 3), ("Copper", 4), ("Not fitted", 5)];
        for (k, (label, which)) in items.iter().enumerate() {
            let r = Rect::new(x + (k % 2) as f32 * (half + 8.0), y + (k / 2) as f32 * 26.0, half, 24.0);
            let mut v = match which {
                0 => self.d3.parts,
                1 => self.d3.silk,
                2 => self.d3.top,
                3 => self.d3.bottom,
                4 => self.d3.copper,
                _ => self.d3.dnp,
            };
            if self.ui.checkbox(r, label, &mut v) {
                match which {
                    0 => self.d3.parts = v,
                    1 => self.d3.silk = v,
                    2 => self.d3.top = v,
                    3 => self.d3.bottom = v,
                    4 => self.d3.copper = v,
                    _ => self.d3.dnp = v,
                }
            }
        }
        y += 84.0;
        self.ui.section(x, y, w, "Exploded view");
        y += 10.0;
        let sr = Rect::new(x, y, w, 24.0);
        self.ui.rrect(Rect::new(sr.x, sr.y + 10.0, sr.w, 4.0), 2.0, t.line);
        self.ui.rrect(Rect::new(sr.x, sr.y + 10.0, sr.w * self.d3.explode, 4.0), 2.0, t.accent);
        draw_circle(sr.x + sr.w * self.d3.explode, sr.y + 12.0, 7.0, t.accent);
        if self.ui.hover(sr) && inp.down[0] {
            self.d3.explode = ((inp.mouse.x - sr.x) / sr.w).clamp(0.0, 1.0);
        }
        y += 32.0;
        self.ui.section(x, y, w, "Views");
        y += 10.0;
        let bw = (w - 16.0) / 5.0;
        for (i, (label, yaw, pitch)) in [("Iso", 0.42f32, 0.62f32), ("Top", 0.0, 1.55), ("Front", 0.0, 0.06), ("Bottom", 0.0, -1.55), ("Fit", f32::NAN, 0.0)].iter().enumerate() {
            if self.ui.button(&format!("v3{}", i), Rect::new(x + i as f32 * (bw + 4.0), y, bw, 26.0), label, false) {
                if yaw.is_nan() {
                    self.fit_3d();
                } else {
                    self.d3.yaw = *yaw;
                    self.d3.pitch = *pitch;
                    self.fit_3d();
                }
            }
        }
        y += 38.0;
        self.ui.section(x, y, w, "Parts and size");
        y += 14.0;
        let (bodies, pads_only, tallest) = match &self.d3.scene {
            Some(s) => {
                let tall = s.parts.iter().fold(None::<(String, f32)>, |acc, p| match acc {
                    Some(a) if a.1 >= p.height => Some(a),
                    _ => Some((p.designator.clone(), p.height)),
                });
                (s.notes.iter().filter(|n| n.body).count(), s.notes.iter().filter(|n| !n.body).count(), tall)
            }
            None => (0, 0, None),
        };
        let bb = self.doc.board.outline_box();
        let th = self.doc.board.thickness;
        let lines = [
            format!("Board {:.1} × {:.1} × {:.1} mm", bb.w(), bb.h(), th),
            match &tallest {
                Some((d, h)) => format!("Tallest part {} · {:.1} mm above the board", d, h),
                None => "No parts placed".into(),
            },
            format!("{} generated bodies · {} without a body", bodies, pads_only),
        ];
        for (k, l) in lines.iter().enumerate() {
            let r = Rect::new(x, y - 4.0, w, 18.0);
            self.ui.text(l, x, y + 4.0, 12.0, t.text2);
            if k == 2 && self.ui.hover(r) {
                let body = self.parts_report();
                self.ui.tooltip("3dparts", "Part bodies", &body, "");
            }
            y += 19.0;
        }
        y += 8.0;
        self.ui.text("PNG size", x, y + 4.0, 11.0, t.text3);
        y += 12.0;
        if let Some(k) = self.ui.segmented(Rect::new(x, y, w * 0.62, 26.0), &["1920", "2560", "3840"], self.d3.export_size) {
            self.d3.export_size = k;
        }
        let mut tr = self.d3.transparent;
        if self.ui.checkbox(Rect::new(x + w * 0.62 + 8.0, y, w * 0.38 - 8.0, 26.0), "No bg", &mut tr) {
            self.d3.transparent = tr;
        }
        y += 32.0;
        if self.ui.button("png3d", Rect::new(x, y, w, 28.0), "Save picture (PNG)", true) {
            let (pw, ph) = [(1920, 1080), (2560, 1440), (3840, 2160)][self.d3.export_size.min(2)];
            self.export_3d_png(pw, ph);
        }
        y += 34.0;
        let hw = (w - 6.0) / 2.0;
        if self.ui.button("step", Rect::new(x, y, hw, 28.0), "STEP model", false) {
            self.run("mfg.step");
        }
        if self.ui.button("obj", Rect::new(x + hw + 6.0, y, hw, 28.0), "OBJ mesh", false) {
            self.run("mfg.obj");
        }
        let _ = Icon::Cube;
    }

    /// Plain-language list of how each part is shown.
    fn parts_report(&self) -> String {
        let Some(s) = &self.d3.scene else { return String::new() };
        let mut fams: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for n in &s.notes {
            let key = if n.body { n.what.clone() } else { format!("No body: {}", n.what) };
            fams.entry(key).or_default().push(n.designator.clone());
        }
        let mut out = String::from("No 3D model files are loaded yet, so every body is generated from its footprint's package.\n");
        for (k, v) in fams.iter().take(18) {
            let list: Vec<&str> = v.iter().take(6).map(|s| s.as_str()).collect();
            out.push_str(&format!("\n{} — {}{}", k, list.join(", "), if v.len() > 6 { format!(" +{}", v.len() - 6) } else { String::new() }));
        }
        if fams.len() > 18 {
            out.push_str(&format!("\n… and {} more kinds", fams.len() - 18));
        }
        out
    }
}
