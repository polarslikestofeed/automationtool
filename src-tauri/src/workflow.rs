//! Workflow file format (version 1).
//!
//! A workflow is one JSON file in the workflows folder. Its file name (without
//! `.json`) is its display name.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    #[serde(default = "format_version")]
    pub version: u32,
    /// Global hotkey, e.g. "Ctrl+Alt+K". Empty or missing means none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// Window to focus before the first step (title substring or `name.exe`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    /// Pause between steps, in milliseconds.
    #[serde(default = "default_delay")]
    pub delay_ms: u64,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Step {
    /// Start a program, file or folder.
    Run {
        path: String,
        #[serde(default)]
        args: String,
    },
    /// Open a web address in the default browser.
    OpenUrl { url: String },
    /// Press a key, optionally with modifiers, one or more times.
    Key {
        key: String,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
        #[serde(default)]
        win: bool,
        #[serde(default = "one")]
        repeat: u32,
    },
    /// Type text exactly as written.
    Text { text: String },
    /// Pause.
    Wait { seconds: f64 },
    /// Bring a window to the front, waiting for it to appear.
    FocusWindow {
        window: String,
        #[serde(default = "default_timeout")]
        timeout: f64,
    },
    /// Click the mouse.
    Click {
        #[serde(default)]
        button: ClickButton,
        x: i32,
        y: i32,
        #[serde(default)]
        relative_to: RelativeTo,
    },
    /// A note. Does nothing when run.
    Comment { text: String },
    /// A step imported from an old .sw file that isn't supported yet. Skipped when
    /// run; kept so it can be converted later.
    Legacy { raw: Value },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ClickButton {
    #[default]
    Left,
    Right,
    Middle,
    Double,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum RelativeTo {
    /// Relative to the top-left corner of the active window.
    #[default]
    Window,
    Screen,
}

fn format_version() -> u32 {
    FORMAT_VERSION
}
fn default_delay() -> u64 {
    50
}
fn default_timeout() -> f64 {
    5.0
}
fn one() -> u32 {
    1
}

impl Workflow {
    pub fn hotkey(&self) -> Option<&str> {
        self.hotkey.as_deref().map(str::trim).filter(|h| !h.is_empty())
    }
    pub fn window(&self) -> Option<&str> {
        self.window.as_deref().map(str::trim).filter(|w| !w.is_empty())
    }
}
