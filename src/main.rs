//! CADCraft — a schematic and PCB design studio.
//!
//! Options:
//!   --screenshot <file.png>   open an example design, draw ~120 frames, save a picture and exit
//!   --self-test <file.json>   drive the editor with scripted input and report the results
//!   --view sch|pcb|3d|mfg|home  (with --screenshot) which screen to capture
//!   --camera iso|top|bottom|front  (with --view 3d) the 3D camera angle
//!   --open <path>             import a KiCad project (.kicad_pro/.kicad_sch/.kicad_pcb or folder)
//!                             or a .cadcraft.json file at start-up

#![windows_subsystem = "windows"]

mod engine;
mod ui;

use macroquad::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use ui::app::{App, Screen, View};
use ui::kit::{Fonts, Input};

static PREV_FOREGROUND: AtomicIsize = AtomicIsize::new(0);
static BACKGROUND: AtomicBool = AtomicBool::new(false);
const CHECK_TITLE: &str = "CADCraft (automated check)";

fn arg_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn conf() -> Conf {
    let background = arg_value("--screenshot").is_some() || arg_value("--self-test").is_some();
    BACKGROUND.store(background, Ordering::SeqCst);
    #[cfg(windows)]
    if background {
        let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        PREV_FOREGROUND.store(h as isize, Ordering::SeqCst);
    }
    Conf {
        window_title: if background { CHECK_TITLE.into() } else { "CADCraft".into() },
        window_width: 1440,
        window_height: 900,
        high_dpi: false,
        sample_count: 4,
        window_resizable: true,
        icon: Some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/icon16.rgba"),
            medium: *include_bytes!("../assets/icon32.rgba"),
            big: *include_bytes!("../assets/icon64.rgba"),
        }),
        ..Default::default()
    }
}

/// Push the check window behind everything and give focus back to what the person was using.
fn send_to_back() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let title: Vec<u16> = CHECK_TITLE.encode_utf16().chain(std::iter::once(0)).collect();
        let me = FindWindowW(std::ptr::null(), title.as_ptr());
        if !me.is_null() {
            SetWindowPos(me, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let prev = PREV_FOREGROUND.load(Ordering::SeqCst);
        if prev != 0 && prev as *mut core::ffi::c_void != me {
            SetForegroundWindow(prev as _);
        }
    }
}

fn load_font(paths: &[&str]) -> Option<Font> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(mut f) = load_ttf_font_from_bytes(&bytes) {
                f.set_filter(FilterMode::Linear);
                return Some(f);
            }
        }
    }
    None
}

#[macroquad::main(conf)]
async fn main() {
    let shot = arg_value("--screenshot");
    let selftest_out = arg_value("--self-test");
    let view = arg_value("--view").unwrap_or_else(|| "sch".into());
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fonts = Fonts {
        ui: load_font(&[&format!("{}\\Fonts\\segoeui.ttf", windir), "/System/Library/Fonts/SFNS.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]),
        bold: load_font(&[&format!("{}\\Fonts\\seguisb.ttf", windir), &format!("{}\\Fonts\\segoeuib.ttf", windir), "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"]),
        mono: load_font(&[&format!("{}\\Fonts\\consola.ttf", windir), "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"]),
        logo: {
            let t = Texture2D::from_file_with_format(include_bytes!("../assets/logo64.png"), Some(ImageFormat::Png));
            t.set_filter(FilterMode::Linear);
            Some(t)
        },
    };
    let automated = shot.is_some() || selftest_out.is_some();
    let mut app = App::new(fonts, automated);
    if arg_value("--theme").as_deref() == Some("light") {
        app.s.dark = false;
        app.ui.t = ui::kit::Theme::light();
    }
    let open = arg_value("--open");
    if let Some(p) = &open {
        // Open a KiCad or CADCraft project given on the command line (also handy for scripts).
        if let Err(e) = app.import_path(std::path::Path::new(p)) {
            app.toast(&e, app.ui.t.error);
        } else if automated && view != "report" {
            app.modal = None;
            app.view = match view.as_str() {
                "pcb" => View::Pcb,
                "3d" => View::D3,
                "mfg" => View::Mfg,
                _ => View::Sch,
            };
        }
    } else if shot.is_some() && view != "home" {
        app.new_from_template("555", "555 blinker");
        app.path = None;
        app.dirty = false;
        app.view = match view.as_str() {
            "pcb" => View::Pcb,
            "3d" => View::D3,
            "mfg" => View::Mfg,
            _ => View::Sch,
        };
        if view == "sch" {
            app.sel = app.doc.comp_by_ref("U1").map(|c| vec![engine::model::Sel::Comp(c.id)]).unwrap_or_default();
        }
    }
    // 3D camera for scripted pictures: --camera iso|top|bottom|front
    match arg_value("--camera").as_deref() {
        Some("top") => (app.d3.yaw, app.d3.pitch) = (0.0, 1.55),
        Some("bottom") => (app.d3.yaw, app.d3.pitch) = (0.0, -1.55),
        Some("front") => (app.d3.yaw, app.d3.pitch) = (0.0, 0.06),
        _ => {}
    }
    if view == "home" || view == "import" {
        app.screen = Screen::Home;
    }
    if view == "import" {
        app.run("file.import");
    }
    if !automated {
        prevent_quit();
    }
    let mut test = ui::selftest::SelfTest::new();
    let mut last_click = (0.0f64, Vec2::ZERO);
    let mut frame: u64 = 0;
    let mut fitted = false;
    loop {
        frame += 1;
        if frame == 2 && BACKGROUND.load(Ordering::SeqCst) {
            send_to_back();
        }
        let inp = if selftest_out.is_some() { test.input(&mut app, frame) } else if automated { Input { time: get_time(), dt: 1.0 / 60.0, mouse: vec2(-100.0, -100.0), ..Default::default() } } else { Input::gather(&mut last_click) };
        app.frame(inp);
        if !fitted && frame == 3 && shot.is_some() {
            app.fit_sch();
            app.fit_pcb();
            fitted = true;
        }
        // Scripted check of the 3D picture export (with --view 3d).
        if frame == 100 && shot.is_some() && view == "3d" && std::env::var("CADCRAFT_EXPORT_DIR").is_ok() {
            app.export_3d_png(1280, 720);
        }
        if let Some(p) = &shot {
            if frame >= 120 {
                let img = get_screen_data();
                if let Some(dir) = std::path::Path::new(p).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                img.export_png(p);
                break;
            }
        }
        if let Some(p) = &selftest_out {
            if test.done || frame > 400 {
                if !test.done {
                    test.steps.push(("finish".into(), false, "self-test did not reach the end".into()));
                }
                if let Some(dir) = std::path::Path::new(p).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(p, test.json());
                break;
            }
        }
        if is_quit_requested() {
            // Closing the window never loses work: unsaved changes are written to the project file first.
            if app.screen == Screen::Editor && app.dirty {
                app.save();
            }
            break;
        }
        next_frame().await;
    }
}
