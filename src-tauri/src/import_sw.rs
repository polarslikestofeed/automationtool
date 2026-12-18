//! Converts old `.sw` workflow files into the new workflow format.
//!
//! Old files are JSON: either a bare array of commands, or
//! `{ "shortcut": "<window>", "hotkey": {key,ctrl,shift,alt}, "commands": [...] }`.
//! Each command is a positional array such as `["send", "c", 1, true, false, false]`.

use crate::workflow::{ClickButton, RelativeTo, Step, Workflow};
use serde_json::Value;

pub fn convert(content: &Value) -> Workflow {
    let commands = content
        .get("commands")
        .or(Some(content))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let window = content
        .get("shortcut")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let hotkey = content.get("hotkey").and_then(convert_hotkey);

    Workflow {
        hotkey,
        window,
        steps: commands.iter().filter_map(convert_command).collect(),
        ..Workflow::default_v1()
    }
}

impl Workflow {
    pub fn default_v1() -> Self {
        serde_json::from_str("{}").expect("empty workflow parses")
    }
}

fn convert_hotkey(h: &Value) -> Option<String> {
    let key = h.get("key").and_then(Value::as_str)?.trim();
    if key.is_empty() {
        return None;
    }
    let flag = |k: &str| h.get(k).and_then(Value::as_bool).unwrap_or(false);
    let mut parts = Vec::new();
    if flag("ctrl") {
        parts.push("Ctrl".to_string());
    }
    if flag("shift") {
        parts.push("Shift".to_string());
    }
    if flag("alt") {
        parts.push("Alt".to_string());
    }
    parts.push(hotkey_key_name(key));
    Some(parts.join("+"))
}

/// Key names as the global shortcut parser expects them.
fn hotkey_key_name(key: &str) -> String {
    if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        let mut c = key.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        }
    }
}

fn s(cmd: &[Value], i: usize) -> String {
    match cmd.get(i) {
        Some(Value::String(v)) => v.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
fn b(cmd: &[Value], i: usize) -> bool {
    cmd.get(i).and_then(Value::as_bool).unwrap_or(false)
}
fn num(cmd: &[Value], i: usize) -> Option<f64> {
    match cmd.get(i) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(v)) => v.trim().parse().ok(),
        _ => None,
    }
}
fn point(v: Option<&Value>) -> Option<(i32, i32)> {
    let a = v?.as_array()?;
    let get = |i: usize| -> Option<i32> {
        match a.get(i)? {
            Value::Number(n) => n.as_f64().map(|f| f.round() as i32),
            Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f.round() as i32),
            _ => None,
        }
    };
    Some((get(0)?, get(1)?))
}

fn legacy(raw: &Value) -> Option<Step> {
    Some(Step::Legacy { raw: raw.clone() })
}

fn convert_command(raw: &Value) -> Option<Step> {
    let cmd = raw.as_array()?;
    let name = cmd.first()?.as_str()?;
    match name {
        "run" => {
            let path = s(cmd, 1);
            (!path.is_empty()).then(|| Step::Run { path, args: String::new() })
        }
        "runUrl" => {
            let url = s(cmd, 2);
            if url.is_empty() {
                return None;
            }
            let url = if url.starts_with("http") { url } else { format!("https://{url}") };
            Some(Step::OpenUrl { url })
        }
        "send" => {
            let key = s(cmd, 1);
            if key.is_empty() {
                return None;
            }
            let repeat = num(cmd, 2).map(|n| n.max(1.0) as u32).unwrap_or(1);
            let key = if key.eq_ignore_ascii_case("win") { "LWin".into() } else { key };
            Some(Step::Key {
                key,
                ctrl: b(cmd, 3),
                shift: b(cmd, 4),
                alt: b(cmd, 5),
                win: false,
                repeat,
            })
        }
        "sendText" => {
            let text = s(cmd, 1);
            (!text.is_empty()).then_some(Step::Text { text })
        }
        "writeCopiedText" => Some(Step::Key {
            key: "v".into(),
            ctrl: true,
            shift: false,
            alt: false,
            win: false,
            repeat: 1,
        }),
        "sleep" => num(cmd, 1).map(|seconds| Step::Wait { seconds }),
        "winActivate" | "winWaitActive" => {
            let window = s(cmd, 1);
            (!window.is_empty()).then_some(Step::FocusWindow { window, timeout: 5.0 })
        }
        "mouseClick" => {
            let (x, y) = point(cmd.get(2))?;
            let button = match s(cmd, 1).as_str() {
                "right" => ClickButton::Right,
                "double" => ClickButton::Double,
                _ => ClickButton::Left,
            };
            Some(Step::Click { button, x, y, relative_to: RelativeTo::Window })
        }
        "comment" => {
            let text = s(cmd, 1);
            (!text.is_empty()).then_some(Step::Comment { text })
        }
        "tutorialTitle" | "tutorialHeader" | "tutorialText" | "tutorialSpacer" => None,
        // if / repeat / prompts / sub-workflows / drag / hold etc. come in milestone 2.
        _ => legacy(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_typical_file() {
        let old = json!({
            "shortcut": "Notepad",
            "hotkey": {"key": "k", "ctrl": true, "shift": false, "alt": true},
            "commands": [
                ["run", "C:/Windows/notepad.exe", "", true],
                ["sendText", "Hello"],
                ["send", "enter", "2", false, false, false],
                ["send", "c", 1, true, false, false],
                ["sleep", "1.5"],
                ["mouseClick", "double", [10, 20], true],
                ["runUrl", "", "example.com"],
                ["tutorialText", "ignored"],
                ["if", "Say hello?", "yes", true],
                ["ifEnd", "", "", true]
            ]
        });
        let wf = convert(&old);
        assert_eq!(wf.hotkey.as_deref(), Some("Ctrl+Alt+K"));
        assert_eq!(wf.window.as_deref(), Some("Notepad"));
        assert_eq!(wf.steps.len(), 9);
        assert!(matches!(&wf.steps[2], Step::Key { key, repeat: 2, .. } if key == "enter"));
        assert!(matches!(&wf.steps[3], Step::Key { ctrl: true, .. }));
        assert!(matches!(&wf.steps[4], Step::Wait { seconds } if *seconds == 1.5));
        assert!(matches!(&wf.steps[5], Step::Click { button: ClickButton::Double, x: 10, y: 20, .. }));
        assert!(matches!(&wf.steps[6], Step::OpenUrl { url } if url == "https://example.com"));
        assert!(matches!(&wf.steps[7], Step::Legacy { .. }));
    }

    #[test]
    fn converts_bare_array() {
        let wf = convert(&json!([["sendText", "hi"]]));
        assert_eq!(wf.steps.len(), 1);
        assert!(wf.hotkey.is_none());
    }

    #[test]
    fn roundtrips_through_json() {
        let wf = convert(&json!([["send", "a", 1, false, true, false], ["comment", "x"]]));
        let text = serde_json::to_string(&wf).unwrap();
        let back: Workflow = serde_json::from_str(&text).unwrap();
        assert_eq!(back.steps.len(), 2);
        assert!(text.contains("\"type\":\"key\""));
    }
}
