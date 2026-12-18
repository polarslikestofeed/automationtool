//! Converts old `.sw` workflow files into the new workflow format.
//!
//! Old files are JSON: either a bare array of commands, or
//! `{ "shortcut": "<window>", "hotkey": {key,ctrl,shift,alt}, "commands": [...] }`.
//! Each command is a positional array such as `["send", "c", 1, true, false, false]`.

use crate::workflow::{ClickButton, Condition, Op, RelativeTo, Step, Subject, Workflow};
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
        steps: {
            let mut answers = 0;
            commands.iter().flat_map(|c| convert_command(c, &mut answers)).collect()
        },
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

fn one(step: Option<Step>) -> Vec<Step> {
    step.into_iter().collect()
}

fn key(cmd: &[Value], i: usize) -> String {
    let k = s(cmd, i);
    if k.eq_ignore_ascii_case("win") { "LWin".into() } else { k }
}

fn convert_command(raw: &Value, answers: &mut u32) -> Vec<Step> {
    let Some(cmd) = raw.as_array() else { return vec![] };
    let Some(name) = cmd.first().and_then(Value::as_str) else { return vec![] };
    let mut next_answer = || {
        *answers += 1;
        if *answers == 1 { "answer".to_string() } else { format!("answer{answers}") }
    };
    match name {
        "run" => {
            let path = s(cmd, 1);
            one((!path.is_empty()).then(|| Step::Run { path, args: String::new() }))
        }
        "runUrl" => {
            let url = s(cmd, 2);
            if url.is_empty() {
                return vec![];
            }
            let url = if url.starts_with("http") { url } else { format!("https://{url}") };
            vec![Step::OpenUrl { url }]
        }
        "send" => {
            let k = key(cmd, 1);
            if k.is_empty() {
                return vec![];
            }
            let repeat = num(cmd, 2).map(|n| n.max(1.0) as u32).unwrap_or(1);
            vec![Step::Key { key: k, ctrl: b(cmd, 3), shift: b(cmd, 4), alt: b(cmd, 5), win: false, repeat }]
        }
        "hold" | "release" => {
            let k = key(cmd, 6);
            if k.is_empty() {
                return vec![];
            }
            vec![Step::KeyHold { key: k, release: name == "release" }]
        }
        "sendText" => {
            let text = s(cmd, 1);
            one((!text.is_empty()).then_some(Step::Text { text }))
        }
        "writeCopiedText" => vec![Step::Text { text: "{{clipboard}}".into() }],
        "insert" => {
            let var = next_answer();
            vec![
                Step::Ask { name: var.clone(), prompt: s(cmd, 1) },
                Step::Text { text: format!("{{{{{var}}}}}") },
            ]
        }
        "sleep" => one(num(cmd, 1).map(|seconds| Step::Wait { seconds })),
        "winActivate" | "winWaitActive" => {
            let window = s(cmd, 1);
            one((!window.is_empty()).then_some(Step::FocusWindow { window, timeout: 5.0 }))
        }
        "mouseClick" => {
            let Some((x, y)) = point(cmd.get(2)) else { return vec![] };
            let button = match s(cmd, 1).as_str() {
                "right" => ClickButton::Right,
                "double" => ClickButton::Double,
                _ => ClickButton::Left,
            };
            vec![Step::Click { button, x, y, relative_to: RelativeTo::Window }]
        }
        "mouseClickDrag" => match (point(cmd.get(2)), point(cmd.get(3))) {
            (Some((from_x, from_y)), Some((to_x, to_y))) => {
                vec![Step::Drag { from_x, from_y, to_x, to_y, relative_to: RelativeTo::Window }]
            }
            _ => vec![],
        },
        // Old "if": ask a question, run the block if the answer matches.
        "if" => {
            let var = next_answer();
            vec![
                Step::Ask { name: var.clone(), prompt: s(cmd, 1) },
                Step::If {
                    condition: Condition {
                        subject: Subject::Variable,
                        variable: var,
                        op: Op::Equals,
                        value: s(cmd, 2),
                        negate: cmd.get(3).and_then(Value::as_bool) == Some(false),
                    },
                },
            ]
        }
        "checkClipboard" | "checkWindow" => vec![Step::If {
            condition: Condition {
                subject: if name == "checkClipboard" { Subject::Clipboard } else { Subject::ActiveWindow },
                variable: String::new(),
                op: Op::Equals,
                value: s(cmd, 2),
                negate: cmd.get(3).and_then(Value::as_bool) == Some(false),
            },
        }],
        "repeat" => vec![Step::Repeat { times: num(cmd, 1).map(|n| n.max(0.0) as u32).unwrap_or(1) }],
        "ifEnd" | "repeatEnd" => vec![Step::End],
        "waitForPress" => vec![Step::Pause { message: s(cmd, 1) }],
        "runWorkflow" => {
            let path = s(cmd, 3).replace('\\', "/");
            if path.is_empty() {
                return vec![];
            }
            let id = match path.strip_suffix(".sw") {
                Some(stem) => format!("{stem}.json"),
                None => format!("{path}.json"),
            };
            vec![Step::RunWorkflow { workflow: id }]
        }
        "comment" => {
            let text = s(cmd, 1);
            one((!text.is_empty()).then_some(Step::Comment { text }))
        }
        "tutorialTitle" | "tutorialHeader" | "tutorialText" | "tutorialSpacer" => vec![],
        _ => one(legacy(raw)),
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
                ["ifEnd", "", "", true],
                ["mysteryStep", 1]
            ]
        });
        let wf = convert(&old);
        assert_eq!(wf.hotkey.as_deref(), Some("Ctrl+Alt+K"));
        assert_eq!(wf.window.as_deref(), Some("Notepad"));
        assert_eq!(wf.steps.len(), 11);
        assert!(matches!(&wf.steps[2], Step::Key { key, repeat: 2, .. } if key == "enter"));
        assert!(matches!(&wf.steps[3], Step::Key { ctrl: true, .. }));
        assert!(matches!(&wf.steps[4], Step::Wait { seconds } if *seconds == 1.5));
        assert!(matches!(&wf.steps[5], Step::Click { button: ClickButton::Double, x: 10, y: 20, .. }));
        assert!(matches!(&wf.steps[6], Step::OpenUrl { url } if url == "https://example.com"));
        assert!(matches!(&wf.steps[7], Step::Ask { name, .. } if name == "answer"));
        assert!(matches!(&wf.steps[8], Step::If { condition } if condition.variable == "answer" && condition.value == "yes"));
        assert!(matches!(&wf.steps[9], Step::End));
        assert!(matches!(&wf.steps[10], Step::Legacy { .. }));
        crate::engine::match_blocks(&wf.steps).unwrap();
    }

    #[test]
    fn converts_logic_steps() {
        let wf = convert(&json!([
            ["repeat", "3"],
            ["checkWindow", "", "Excel", false],
            ["hold", "", 1, false, false, false, "ctrl"],
            ["mouseClickDrag", "drag", [1, 2], [30, 40]],
            ["release", "", 1, false, false, false, "ctrl"],
            ["ifEnd", "", "", true],
            ["repeatEnd"],
            ["insert", "Name?"],
            ["insert", "City?"],
            ["waitForPress", "do the thing"],
            ["runWorkflow", "", "", "sub\\Other.sw"],
            ["writeCopiedText"]
        ]));
        let s = &wf.steps;
        assert!(matches!(&s[0], Step::Repeat { times: 3 }));
        assert!(matches!(&s[1], Step::If { condition } if condition.negate && condition.subject == Subject::ActiveWindow));
        assert!(matches!(&s[2], Step::KeyHold { key, release: false } if key == "ctrl"));
        assert!(matches!(&s[3], Step::Drag { to_x: 30, to_y: 40, .. }));
        assert!(matches!(&s[4], Step::KeyHold { release: true, .. }));
        assert!(matches!(&s[8], Step::Text { text } if text == "{{answer}}"));
        assert!(matches!(&s[10], Step::Text { text } if text == "{{answer2}}"));
        assert!(matches!(&s[11], Step::Pause { message } if message == "do the thing"));
        assert!(matches!(&s[12], Step::RunWorkflow { workflow } if workflow == "sub/Other.json"));
        assert!(matches!(&s[13], Step::Text { text } if text == "{{clipboard}}"));
        crate::engine::match_blocks(s).unwrap();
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
