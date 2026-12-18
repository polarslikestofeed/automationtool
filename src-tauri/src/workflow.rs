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
    /// Hold a key down, or release it.
    KeyHold {
        key: String,
        #[serde(default)]
        release: bool,
    },
    /// Drag with the left mouse button.
    Drag {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
        #[serde(default)]
        relative_to: RelativeTo,
    },
    /// Start a block that runs only when the condition holds.
    If { condition: Condition },
    /// Optional middle of an If block.
    Else,
    /// Start a block that runs `times` times. `{{repeat}}` is the 1-based count.
    Repeat {
        #[serde(default = "one")]
        times: u32,
    },
    /// Closes the nearest open If or Repeat.
    End,
    /// Store a value (templates allowed) in a variable.
    SetVariable { name: String, value: String },
    /// Ask for a value in a small dialog and store it in a variable.
    Ask {
        name: String,
        #[serde(default)]
        prompt: String,
    },
    /// Copy the selection (Ctrl+C) and store it in a variable.
    CopySelection { name: String },
    /// Put text (templates allowed) on the clipboard.
    SetClipboard { text: String },
    /// Run another workflow's steps here, sharing variables.
    RunWorkflow { workflow: String },
    /// Show a message and wait until the user clicks Continue or presses the
    /// continue hotkey.
    Pause {
        #[serde(default)]
        message: String,
    },
    /// A note. Does nothing when run.
    Comment { text: String },
    /// A step imported from an old .sw file that isn't supported yet. Skipped when
    /// run; kept so it can be converted later.
    Legacy { raw: Value },
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Condition {
    pub subject: Subject,
    /// Variable name, when `subject` is `variable`.
    #[serde(default)]
    pub variable: String,
    #[serde(default)]
    pub op: Op,
    /// Text to compare with (templates allowed), or the window to look for.
    #[serde(default)]
    pub value: String,
    /// Run the block when the condition is NOT true.
    #[serde(default)]
    pub negate: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Subject {
    #[default]
    Clipboard,
    Variable,
    /// The active window matches `value`.
    ActiveWindow,
    /// Some window matching `value` is open.
    WindowExists,
}

/// Text comparisons ignore case and surrounding whitespace.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    #[default]
    Equals,
    Contains,
    StartsWith,
    EndsWith,
    IsEmpty,
    /// Regular expression.
    Matches,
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
