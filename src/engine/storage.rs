//! Local project storage, autosave/recovery and user settings.

use super::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const EXT: &str = "cadcraft.json";
/// Project files saved by earlier builds (when the app was called Copperleaf) still open.
pub const LEGACY_EXT: &str = "cleaf.json";

pub fn home_dir() -> PathBuf {
    std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

pub fn projects_dir() -> PathBuf {
    let d = home_dir().join("Documents").join("CADCraft Projects");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The folder earlier builds saved into; read (never moved or changed) so old projects still show up.
pub fn legacy_projects_dir() -> PathBuf {
    home_dir().join("Documents").join("Copperleaf Projects")
}

fn config_dir(name: &str) -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| home_dir().join(".config"));
    base.join(name)
}

pub fn settings_path() -> PathBuf {
    let d = config_dir("CADCraft");
    let _ = std::fs::create_dir_all(&d);
    d.join("settings.json")
}

pub fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        "Untitled".into()
    } else {
        n
    }
}

pub fn project_path(name: &str) -> PathBuf {
    projects_dir().join(format!("{}.{}", safe_name(name), EXT))
}

pub fn autosave_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy().to_string();
    PathBuf::from(s.replace(&format!(".{}", EXT), ".autosave.json").replace(&format!(".{}", LEGACY_EXT), ".autosave.json"))
}

pub fn save(doc: &Document, path: &Path) -> Result<(), String> {
    let s = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, s).map_err(|e| format!("Could not write {}: {}", path.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not replace {}: {}", path.display(), e))?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Document, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("Could not open {}: {}", path.display(), e))?;
    serde_json::from_str(&s).map_err(|e| format!("{} is not a CADCraft project or is damaged ({})", path.display(), e))
}

pub fn modified(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct ProjectEntry {
    pub name: String,
    pub path: PathBuf,
    pub modified: u64,
    pub has_recovery: bool,
}

pub fn list_projects() -> Vec<ProjectEntry> {
    let mut v: Vec<ProjectEntry> = vec![];
    for dir in [projects_dir(), legacy_projects_dir()] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let n = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let stem = n.strip_suffix(&format!(".{}", EXT)).or_else(|| n.strip_suffix(&format!(".{}", LEGACY_EXT)));
            if let Some(stem) = stem {
                if v.iter().any(|x| x.name == stem) {
                    continue;
                }
                let auto = autosave_path(&p);
                v.push(ProjectEntry { name: stem.to_string(), modified: modified(&p), has_recovery: auto.exists() && modified(&auto) > modified(&p), path: p });
            }
        }
    }
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

pub fn user_library_path() -> PathBuf {
    projects_dir().join("My Library.parts.json")
}

pub fn load_user_parts() -> Vec<PartDef> {
    std::fs::read_to_string(user_library_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_user_parts(parts: &[PartDef]) {
    if let Ok(s) = serde_json::to_string_pretty(parts) {
        let _ = std::fs::write(user_library_path(), s);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub dark: bool,
    pub pro: bool,
    pub mil: bool,
    pub live_checks: bool,
    pub autosave_secs: u32,
    pub left_w: f32,
    pub right_w: f32,
    pub left_open: bool,
    pub right_open: bool,
    /// Panel id -> true when docked on the right.
    pub panel_right: BTreeMap<String, bool>,
    pub keys: BTreeMap<String, String>,
    pub onboarded: bool,
    pub show_hints: bool,
    pub sch_grid: f32,
    pub pcb_grid: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let mut pr = BTreeMap::new();
        pr.insert("library".into(), false);
        pr.insert("project".into(), false);
        pr.insert("layers".into(), false);
        pr.insert("inspector".into(), true);
        pr.insert("issues".into(), true);
        Settings {
            dark: true,
            pro: false,
            mil: false,
            live_checks: true,
            autosave_secs: 30,
            left_w: 290.0,
            right_w: 320.0,
            left_open: true,
            right_open: true,
            panel_right: pr,
            keys: BTreeMap::new(),
            onboarded: false,
            show_hints: true,
            sch_grid: 10.0,
            pcb_grid: 0.5,
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let read = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok());
        read(settings_path()).or_else(|| read(config_dir("Copperleaf").join("settings.json"))).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(settings_path(), s);
        }
    }
}
