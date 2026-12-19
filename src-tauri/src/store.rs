//! Settings and the workflows folder. Everything is local files; nothing
//! here touches the network.

use crate::workflow::Workflow;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const EXT: &str = "json";
const PORTABLE_DIR: &str = "Keyflow Workflows";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub workflows_dir: PathBuf,
    /// Hotkey that stops a running workflow.
    #[serde(default = "default_stop_hotkey")]
    pub stop_hotkey: String,
    /// Hotkey that pops up the quick menu of workflows.
    #[serde(default = "default_menu_hotkey")]
    pub menu_hotkey: String,
    /// Hotkey that continues a workflow waiting at a Pause step.
    #[serde(default = "default_continue_hotkey")]
    pub continue_hotkey: String,
}

fn default_stop_hotkey() -> String {
    "Ctrl+Alt+Escape".into()
}
fn default_menu_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}
fn default_continue_hotkey() -> String {
    "Ctrl+Alt+Enter".into()
}

impl Settings {
    fn default_with(dir: PathBuf) -> Self {
        Settings {
            workflows_dir: dir,
            stop_hotkey: default_stop_hotkey(),
            menu_hotkey: default_menu_hotkey(),
            continue_hotkey: default_continue_hotkey(),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowSummary {
    /// Path relative to the workflows folder, with `/` separators.
    pub id: String,
    pub name: String,
    pub hotkey: Option<String>,
    pub error: Option<String>,
}

pub struct Store {
    settings_path: PathBuf,
    pub settings: Settings,
}

impl Store {
    pub fn load(config_dir: PathBuf) -> Self {
        // Portable mode: a "Keyflow Workflows" folder next to the exe means
        // settings and workflows both live beside it, not in the user profile.
        let portable_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join(PORTABLE_DIR)))
            .filter(|d| d.is_dir());
        let config_dir = portable_dir
            .as_ref()
            .and_then(|d| d.parent().map(Path::to_path_buf))
            .unwrap_or(config_dir);
        let settings_path = config_dir.join("settings.json");
        let default_dir = portable_dir.unwrap_or_else(|| {
            dirs::document_dir().unwrap_or_else(|| config_dir.clone()).join(PORTABLE_DIR)
        });
        let settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
            .unwrap_or_else(|| Settings::default_with(default_dir));
        let store = Store { settings_path, settings };
        let _ = store.save_settings();
        let _ = fs::create_dir_all(&store.settings.workflows_dir);
        store
    }

    pub fn save_settings(&self) -> Result<(), String> {
        if let Some(parent) = self.settings_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&self.settings).map_err(|e| e.to_string())?;
        fs::write(&self.settings_path, text).map_err(|e| e.to_string())
    }

    pub fn dir(&self) -> &Path {
        &self.settings.workflows_dir
    }

    /// Resolve an id to a path, refusing anything that escapes the folder.
    pub fn path_of(&self, id: &str) -> Result<PathBuf, String> {
        let rel = Path::new(id);
        let ok = rel.components().all(|c| matches!(c, Component::Normal(_)));
        if !ok || id.is_empty() {
            return Err(format!("Invalid workflow name: {id}"));
        }
        Ok(self.dir().join(rel))
    }

    pub fn list(&self) -> Vec<WorkflowSummary> {
        let mut files = Vec::new();
        walk(self.dir(), &mut files);
        let mut out: Vec<WorkflowSummary> = files
            .into_iter()
            .filter_map(|p| {
                let rel = p.strip_prefix(self.dir()).ok()?;
                let id = rel.to_string_lossy().replace('\\', "/");
                let name = id.trim_end_matches(&format!(".{EXT}")).to_string();
                Some(match read_workflow(&p) {
                    Ok(wf) => WorkflowSummary {
                        id,
                        name,
                        hotkey: wf.hotkey().map(String::from),
                        error: None,
                    },
                    Err(e) => WorkflowSummary { id, name, hotkey: None, error: Some(e) },
                })
            })
            .collect();
        out.sort_by_key(|w| w.name.to_lowercase());
        out
    }

    pub fn read(&self, id: &str) -> Result<Workflow, String> {
        read_workflow(&self.path_of(id)?)
    }

    pub fn write(&self, id: &str, wf: &Workflow) -> Result<(), String> {
        let path = self.path_of(id)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(wf).map_err(|e| e.to_string())?;
        fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let (a, b) = (self.path_of(from)?, self.path_of(to)?);
        if b.exists() {
            return Err(format!("A workflow named {to} already exists"));
        }
        if let Some(parent) = b.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(a, b).map_err(|e| e.to_string())
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        fs::remove_file(self.path_of(id)?).map_err(|e| e.to_string())
    }

    /// Changes whenever a workflow file is added, removed or modified.
    pub fn signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut files = Vec::new();
        walk(self.dir(), &mut files);
        files.sort();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.dir().hash(&mut h);
        for f in files {
            f.hash(&mut h);
            if let Ok(m) = fs::metadata(&f) {
                m.len().hash(&mut h);
                m.modified().ok().hash(&mut h);
            }
        }
        h.finish()
    }

    /// A free id for `name`, adding " (2)", " (3)"... if taken.
    pub fn free_id(&self, name: &str) -> String {
        let clean: String = name
            .chars()
            .map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c })
            .collect();
        let clean = clean.trim().trim_end_matches('.').to_string();
        let base = if clean.is_empty() { "Untitled".to_string() } else { clean };
        let mut id = format!("{base}.{EXT}");
        let mut n = 2;
        while self.dir().join(&id).exists() {
            id = format!("{base} ({n}).{EXT}");
            n += 1;
        }
        id
    }
}

fn read_workflow(path: &Path) -> Result<Workflow, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("Couldn't read {}: {e}", path.display()))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some(EXT) {
            out.push(p);
        }
    }
}
