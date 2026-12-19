//! Turns recorded input events into workflow steps.
//!
//! The platform layer only captures events while the user is recording
//! (see `platform::Recorder`); this module is pure logic so it can be tested.

use crate::workflow::{ClickButton, RelativeTo, Step};

#[derive(Clone, Debug, PartialEq)]
pub enum EvKind {
    /// `ch` is the character the key would type with the recorded
    /// Shift/Caps state, if it types one.
    KeyDown { vk: u16, ch: Option<char> },
    KeyUp { vk: u16 },
    MouseDown { button: ClickButton, x: i32, y: i32 },
    MouseUp { button: ClickButton, x: i32, y: i32 },
}

#[derive(Clone, Debug)]
pub struct Ev {
    /// Milliseconds since recording started.
    pub t: u64,
    pub kind: EvKind,
    /// Program of the active window (e.g. `notepad.exe`), if known.
    pub exe: String,
    /// Top-left corner of the active window.
    pub origin: (i32, i32),
    /// The event went to one of Keyflow's own windows.
    pub own: bool,
}

pub struct Options {
    /// The stop hotkey as text ("Ctrl+Alt+Escape"), dropped from the end.
    pub stop_hotkey: String,
    /// Pauses at least this long become Wait steps.
    pub min_wait_ms: u64,
}

const VK_BACK: u16 = 0x08;

fn modifier(vk: u16) -> Option<usize> {
    match vk {
        0x10 | 0xA0 | 0xA1 => Some(1), // shift
        0x11 | 0xA2 | 0xA3 => Some(0), // ctrl
        0x12 | 0xA4 | 0xA5 => Some(2), // alt
        0x5B | 0x5C => Some(3),        // win
        _ => None,
    }
}

/// Name for a key step, matching what `keys::named_vk` and the editor accept.
pub fn key_name(vk: u16, ch: Option<char>) -> Option<String> {
    let name = match vk {
        0x41..=0x5A => return Some(((vk as u8) as char).to_ascii_lowercase().to_string()),
        0x30..=0x39 => return Some(((vk as u8) as char).to_string()),
        0x70..=0x87 => return Some(format!("F{}", vk - 0x70 + 1)),
        0x60..=0x69 => return Some(format!("Numpad{}", vk - 0x60)),
        0x0D => "Enter",
        0x09 => "Tab",
        0x1B => "Esc",
        0x20 => "Space",
        0x08 => "Backspace",
        0x2E => "Delete",
        0x2D => "Insert",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x26 => "Up",
        0x28 => "Down",
        0x25 => "Left",
        0x27 => "Right",
        0x2C => "PrintScreen",
        0x5D => "AppsKey",
        0x14 => "CapsLock",
        0x13 => "Pause",
        0xAF => "Volume_Up",
        0xAE => "Volume_Down",
        0xAD => "Volume_Mute",
        0xB3 => "Media_Play_Pause",
        0xB0 => "Media_Next",
        0xB1 => "Media_Prev",
        _ => {
            // Punctuation: use the unshifted character if there is one.
            return ch.filter(|c| !c.is_control()).map(|c| c.to_string());
        }
    };
    Some(name.to_string())
}

pub fn to_steps(events: &[Ev], opts: &Options) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut mods = [false; 4]; // ctrl, shift, alt, win
    let mut last_exe = String::new();
    let mut last_action_t: Option<u64> = None;
    let mut pending_down: Option<(ClickButton, i32, i32, (i32, i32))> = None;
    let mut last_click: Option<(u64, i32, i32)> = None;

    // Start a new step: add a Wait for long pauses and a FocusWindow when the
    // user switched programs.
    let begin = |steps: &mut Vec<Step>, ev: &Ev, last_exe: &mut String, last_t: &mut Option<u64>| {
        if let Some(prev) = *last_t {
            let gap = ev.t.saturating_sub(prev);
            if gap >= opts.min_wait_ms {
                let secs = ((gap as f64 / 500.0).round() * 0.5).clamp(0.5, 30.0);
                steps.push(Step::Wait { seconds: secs });
            }
        }
        if !ev.exe.is_empty() && !ev.exe.eq_ignore_ascii_case(last_exe) {
            steps.push(Step::FocusWindow { window: ev.exe.clone(), timeout: 5.0 });
            *last_exe = ev.exe.clone();
        }
    };

    for ev in events {
        // Track modifiers even for our own windows so state stays right.
        match ev.kind {
            EvKind::KeyDown { vk, .. } | EvKind::KeyUp { vk } => {
                if let Some(i) = modifier(vk) {
                    mods[i] = matches!(ev.kind, EvKind::KeyDown { .. });
                    continue;
                }
            }
            _ => {}
        }
        if ev.own {
            pending_down = None;
            continue;
        }
        match &ev.kind {
            EvKind::KeyDown { vk, ch } => {
                let [ctrl, shift, alt, win] = mods;
                let plain = !ctrl && !alt && !win;
                let printable = ch.filter(|c| !c.is_control());
                // Typing: grow the current Text step.
                if plain {
                    if let Some(c) = printable {
                        if let Some(Step::Text { text }) = steps.last_mut() {
                            text.push(c);
                            last_action_t = Some(ev.t);
                            continue;
                        }
                        begin(&mut steps, ev, &mut last_exe, &mut last_action_t);
                        steps.push(Step::Text { text: c.to_string() });
                        last_action_t = Some(ev.t);
                        continue;
                    }
                    if *vk == VK_BACK && !shift {
                        if let Some(Step::Text { text }) = steps.last_mut() {
                            text.pop();
                            if text.is_empty() {
                                steps.pop();
                            }
                            last_action_t = Some(ev.t);
                            continue;
                        }
                    }
                }
                let Some(key) = key_name(*vk, *ch) else { continue };
                // Repeated identical key presses become one step with a count.
                if let Some(Step::Key { key: k, ctrl: c, shift: s, alt: a, win: w, repeat }) = steps.last_mut() {
                    let quick = last_action_t.is_some_and(|t| ev.t.saturating_sub(t) < opts.min_wait_ms);
                    if quick && *k == key && (*c, *s, *a, *w) == (ctrl, shift, alt, win) {
                        *repeat += 1;
                        last_action_t = Some(ev.t);
                        continue;
                    }
                }
                begin(&mut steps, ev, &mut last_exe, &mut last_action_t);
                steps.push(Step::Key { key, ctrl, shift, alt, win, repeat: 1 });
                last_action_t = Some(ev.t);
            }
            EvKind::KeyUp { .. } => {}
            EvKind::MouseDown { button, x, y } => {
                pending_down = Some((*button, *x, *y, ev.origin));
            }
            EvKind::MouseUp { button, x, y } => {
                let Some((b, dx, dy, origin)) = pending_down.take() else { continue };
                if b != *button {
                    continue;
                }
                let (rx, ry) = (dx - origin.0, dy - origin.1);
                let moved = (x - dx).abs().max((y - dy).abs()) > 6;
                if moved && b == ClickButton::Left {
                    begin(&mut steps, ev, &mut last_exe, &mut last_action_t);
                    steps.push(Step::Drag {
                        from_x: rx,
                        from_y: ry,
                        to_x: x - origin.0,
                        to_y: y - origin.1,
                        relative_to: RelativeTo::Window,
                    });
                    last_click = None;
                } else {
                    // Second quick left click on the same spot: a double click.
                    let double = b == ClickButton::Left
                        && last_click.is_some_and(|(t, px, py)| {
                            ev.t.saturating_sub(t) < 450 && (px - rx).abs() <= 4 && (py - ry).abs() <= 4
                        })
                        && matches!(steps.last(), Some(Step::Click { button: ClickButton::Left, .. }));
                    if double {
                        if let Some(Step::Click { button, .. }) = steps.last_mut() {
                            *button = ClickButton::Double;
                        }
                        last_click = None;
                    } else {
                        begin(&mut steps, ev, &mut last_exe, &mut last_action_t);
                        steps.push(Step::Click { button: b, x: rx, y: ry, relative_to: RelativeTo::Window });
                        last_click = (b == ClickButton::Left).then_some((ev.t, rx, ry));
                    }
                }
                last_action_t = Some(ev.t);
            }
        }
    }

    // Drop the stop hotkey itself if it got recorded.
    if let Some(Step::Key { key, ctrl, shift, alt, win, .. }) = steps.last() {
        if hotkey_matches(&opts.stop_hotkey, key, *ctrl, *shift, *alt, *win) {
            steps.pop();
        }
    }
    while matches!(steps.last(), Some(Step::Wait { .. } | Step::FocusWindow { .. })) {
        steps.pop();
    }
    steps
}

fn hotkey_matches(hotkey: &str, key: &str, ctrl: bool, shift: bool, alt: bool, win: bool) -> bool {
    let parts: Vec<String> = hotkey.split('+').map(|p| p.trim().to_lowercase()).collect();
    let Some(k) = parts.last() else { return false };
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(&p.as_str()));
    let k = match k.as_str() {
        "escape" => "esc".to_string(),
        "enter" | "return" => "enter".to_string(),
        other => other.trim_start_matches("key").trim_start_matches("digit").to_string(),
    };
    k == key.to_lowercase()
        && has(&["ctrl", "control"]) == ctrl
        && has(&["shift"]) == shift
        && has(&["alt"]) == alt
        && has(&["super", "win", "meta", "cmd"]) == win
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(t: u64, kind: EvKind) -> Ev {
        Ev { t, kind, exe: "notepad.exe".into(), origin: (100, 50), own: false }
    }
    fn down(t: u64, vk: u16, ch: Option<char>) -> Ev {
        ev(t, EvKind::KeyDown { vk, ch })
    }
    fn up(t: u64, vk: u16) -> Ev {
        ev(t, EvKind::KeyUp { vk })
    }
    fn opts() -> Options {
        Options { stop_hotkey: "Ctrl+Alt+Escape".into(), min_wait_ms: 1000 }
    }

    #[test]
    fn typing_becomes_text() {
        let evs = vec![
            down(0, 0x10, None),
            down(10, 0x48, Some('H')),
            up(20, 0x10),
            down(30, 0x49, Some('i')),
            down(40, 0x58, Some('x')),
            down(50, VK_BACK, None),
            down(60, 0x0D, Some('\r')),
        ];
        let s = to_steps(&evs, &opts());
        assert!(matches!(&s[0], Step::FocusWindow { window, .. } if window == "notepad.exe"));
        assert!(matches!(&s[1], Step::Text { text } if text == "Hi"));
        assert!(matches!(&s[2], Step::Key { key, .. } if key == "Enter"));
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn shortcuts_waits_and_repeats() {
        let evs = vec![
            down(0, 0x11, None),
            down(10, 0x43, Some('c')),
            up(20, 0x11),
            down(3000, 0x09, Some('\t')),
            down(3100, 0x09, Some('\t')),
            down(3200, 0x09, Some('\t')),
        ];
        let s = to_steps(&evs, &opts());
        assert!(matches!(&s[1], Step::Key { key, ctrl: true, .. } if key == "c"));
        assert!(matches!(&s[2], Step::Wait { seconds } if *seconds == 3.0));
        assert!(matches!(&s[3], Step::Key { key, repeat: 3, .. } if key == "Tab"));
    }

    #[test]
    fn clicks_doubles_and_drags() {
        let l = ClickButton::Left;
        let evs = vec![
            ev(0, EvKind::MouseDown { button: l, x: 150, y: 80 }),
            ev(50, EvKind::MouseUp { button: l, x: 150, y: 80 }),
            ev(200, EvKind::MouseDown { button: l, x: 151, y: 80 }),
            ev(250, EvKind::MouseUp { button: l, x: 151, y: 80 }),
            ev(900, EvKind::MouseDown { button: l, x: 110, y: 60 }),
            ev(1000, EvKind::MouseUp { button: l, x: 300, y: 60 }),
            ev(1200, EvKind::MouseDown { button: ClickButton::Right, x: 120, y: 70 }),
            ev(1250, EvKind::MouseUp { button: ClickButton::Right, x: 120, y: 70 }),
        ];
        let s = to_steps(&evs, &opts());
        assert!(matches!(&s[1], Step::Click { button: ClickButton::Double, x: 50, y: 30, .. }));
        assert!(matches!(&s[2], Step::Drag { from_x: 10, from_y: 10, to_x: 200, to_y: 10, .. }));
        assert!(matches!(&s[3], Step::Click { button: ClickButton::Right, x: 20, y: 20, .. }));
    }

    #[test]
    fn drops_own_windows_and_stop_hotkey() {
        let mut own = ev(0, EvKind::MouseDown { button: ClickButton::Left, x: 1, y: 1 });
        own.own = true;
        let mut own_up = ev(10, EvKind::MouseUp { button: ClickButton::Left, x: 1, y: 1 });
        own_up.own = true;
        let mut other = down(100, 0x41, Some('a'));
        other.exe = "excel.exe".into();
        let evs = vec![
            own,
            own_up,
            other,
            down(5000, 0x11, None),
            down(5010, 0x12, None),
            down(5020, 0x1B, Some('\u{1b}')),
        ];
        let s = to_steps(&evs, &opts());
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(matches!(&s[0], Step::FocusWindow { window, .. } if window == "excel.exe"));
        assert!(matches!(&s[1], Step::Text { text } if text == "a"));
    }
}
