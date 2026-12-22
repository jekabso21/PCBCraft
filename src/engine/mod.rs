//! The EDA engine: data model, connectivity, checks and exports.
//! It has no dependency on the user interface, so it can be tested and scripted on its own.

pub mod body3d;
pub mod checks;
pub mod export;
pub mod geom;
pub mod kicad;
pub mod library;
pub mod model;
pub mod netlist;
pub mod ops;
pub mod storage;
pub mod templates;

#[cfg(test)]
mod tests {
    use super::*;
    use library::Library;

    #[test]
    fn led_template_nets() {
        let lib = Library::new();
        let d = templates::build("led", "t", &lib);
        let info = netlist::extract(&d, &lib);
        assert!(info.nets.iter().any(|n| n.name == "GND" && n.pins.len() == 2));
        assert!(info.nets.iter().any(|n| n.name == "+5V" && n.pins.len() == 2));
        assert!(info.unconnected_pins.is_empty());
    }

    #[test]
    fn blinker_checks_and_exports() {
        let lib = Library::new();
        let d = templates::build("555", "t", &lib);
        let info = netlist::extract(&d, &lib);
        let erc = checks::erc(&d, &lib, &info);
        assert!(erc.iter().all(|i| i.sev != checks::Severity::Error), "{:?}", erc.iter().map(|i| &i.title).collect::<Vec<_>>());
        let cu = netlist::copper(&d, &lib, &info);
        assert!(cu.unrouted > 0);
        let g = export::gerber(&export::layer_prims(&d, &lib, &cu, model::Layer::TopCu), "Copper,L1,Top", "top");
        assert!(g.contains("M02*"));
        assert!(export::step(&d, &lib).contains("FACETED_BREP"));
    }

    #[test]
    fn impedance() {
        let w = ops::microstrip_width(50.0, 0.2, 0.035, 4.5);
        assert!((ops::microstrip_z0(w, 0.2, 0.035, 4.5) - 50.0).abs() < 0.5);
    }
}

#[cfg(test)]
mod kicad_import {
    use super::*;
    use std::collections::BTreeMap;

    /// Import the KiCad projects installed on this computer (KiCad's demos and the
    /// person's own projects) and report how faithfully the connections came across.
    /// Run with `cargo test kicad -- --nocapture` to see the details.
    #[test]
    fn kicad_projects_import() {
        let lib = library::Library::new();
        let demos = std::path::Path::new("C:/Program Files/KiCad/10.0/share/kicad/demos");
        let home = storage::home_dir().join("Documents").join("KiCad");
        let mut list = vec![];
        for p in ["complex_hierarchy/complex_hierarchy.kicad_pro", "pic_programmer/pic_programmer.kicad_pro", "video/video.kicad_pro", "stickhub/StickHub.kicad_pro", "ecc83/ecc83-pp.kicad_pro", "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213.kicad_pro", "interf_u/interf_u.kicad_pro", "sonde xilinx/sonde xilinx.kicad_pro", "multichannel/multichannel_mixer.kicad_pro"] {
            list.push(demos.join(p));
        }
        list.push(home.join("gimbal-power-board/gimbal-power-board.kicad_pro"));
        list.push(home.join("mipi-camera-adapter/mipi-camera-adapter-base.kicad_pro"));
        let mut ran = 0;
        for p in list.iter().filter(|p| p.exists()) {
            let t0 = std::time::Instant::now();
            let (doc, rep) = match kicad::import(p, &lib) {
                Ok(x) => x,
                Err(e) => panic!("{}: {}", p.display(), e),
            };
            ran += 1;
            let info = netlist::extract(&doc, &lib);
            let cu = netlist::copper(&doc, &lib, &info);
            let erc = checks::erc(&doc, &lib, &info);
            let drc = checks::drc(&doc, &lib, &info, &cu);
            let mut codes: BTreeMap<String, usize> = BTreeMap::new();
            for i in erc.iter().chain(drc.iter()) {
                if i.sev == checks::Severity::Error {
                    *codes.entry(i.code.to_string()).or_default() += 1;
                }
            }
            // Track ends that touch copper of a different net would be a mapping mistake.
            let mut foreign = 0;
            let mut bare = 0;
            for t in &doc.board.tracks {
                for e in [t.a, t.b] {
                    let hit_same = cu.pads.iter().any(|pd| pd.on(t.layer) && pd.net == t.net && pd.bx().grow(0.01).contains(e))
                        || doc.board.vias.iter().any(|v| v.net == t.net && v.pos.dist(e) <= v.dia / 2.0 + 0.01)
                        || doc.board.tracks.iter().any(|o| o.id != t.id && o.layer == t.layer && (o.a.near(e, 0.01) || o.b.near(e, 0.01) || geom::dist_pt_seg(e, o.a, o.b) < 0.01));
                    let hit_other = cu.pads.iter().any(|pd| pd.on(t.layer) && !pd.net.is_empty() && pd.net != t.net && pd.bx().contains(e));
                    if hit_other {
                        foreign += 1;
                    } else if !hit_same {
                        bare += 1;
                    }
                }
            }
            println!(
                "\n== {} ({:.1}s)\n   {}\n   unrouted {} of {} nets routed {}; track ends on another net's pad: {}, track ends touching nothing: {}\n   errors: {:?}",
                rep.project,
                t0.elapsed().as_secs_f32(),
                rep.summary(),
                cu.unrouted,
                cu.total_nets,
                cu.routed_nets,
                foreign,
                bare,
                codes
            );
            for n in &rep.notes {
                println!("   note: {}", n);
            }
            if std::env::var("CADCRAFT_DEBUG").is_ok() {
                for i in drc.iter().filter(|i| i.code == "DRC-SHORT").take(4) {
                    println!("   short: {} at {:.2},{:.2}", i.title, i.pos.x, i.pos.y);
                }
                let n = if rep.project == "StickHub" { 40 } else { 4 };
                for i in drc.iter().filter(|i| i.code == "DRC-CLEARANCE").take(n) {
                    println!("   clearance: {} at {:.2},{:.2}", i.title, i.pos.x, i.pos.y);
                }
                println!("   rules: clearance {} track {} classes {:?}", doc.rules.clearance, doc.rules.track_width, doc.rules.classes.iter().map(|c| (c.name.clone(), c.clearance, c.patterns.len())).collect::<Vec<_>>());
            }
            assert!(!doc.components.is_empty() || doc.board.tracks.is_empty(), "{}: nothing imported", rep.project);
        }
        println!("\nimported {} KiCad project(s)", ran);
    }

    #[test]
    fn kicad_symbol_orientation() {
        // KiCad rotates first, then mirrors in page space.
        for a in [0.0, 90.0, 180.0, 270.0] {
            for m in [None, Some("x"), Some("y")] {
                let k = ((a / 90.0f64).round() as u8) % 4;
                let (r, mi) = kicad_orient_for_test(a, m);
                for v in [geom::pt(3.0, 1.0), geom::pt(-2.0, 5.0)] {
                    let kv = v.rot(k);
                    let kv = match m {
                        Some("x") => geom::pt(kv.x, -kv.y),
                        Some("y") => geom::pt(-kv.x, kv.y),
                        _ => kv,
                    };
                    let ov = (if mi { v.mirror_x() } else { v }).rot(r);
                    assert!(ov.near(kv, 1e-4), "angle {} mirror {:?}", a, m);
                }
            }
        }
    }

    fn kicad_orient_for_test(a: f64, m: Option<&str>) -> (u8, bool) {
        kicad::sym_orient_pub(a, m)
    }
}

#[cfg(test)]
mod templates_clean {
    /// Every template opens with no errors — only "still to route" warnings and tips.
    #[test]
    fn templates_have_no_errors() {
        let lib = super::library::Library::new();
        for t in ["blank", "led", "555", "reg"] {
            let d = super::templates::build(t, "t", &lib);
            let info = super::netlist::extract(&d, &lib);
            let cu = super::netlist::copper(&d, &lib, &info);
            for i in super::checks::erc(&d, &lib, &info).iter().chain(super::checks::drc(&d, &lib, &info, &cu).iter()) {
                assert!(!matches!(i.sev, super::checks::Severity::Error), "{}: {}", t, i.title);
            }
        }
    }
}
