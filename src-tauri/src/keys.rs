//! Key names to Windows virtual-key codes.
//!
//! Names are case-insensitive and follow AutoHotkey's naming where it's
//! common (so old .sw files keep working): `enter`, `esc`, `pgup`, `f5`...
//! Single characters (`a`, `7`, `;`) are resolved by the platform layer using
//! the current keyboard layout.

/// (virtual-key code, is extended key)
pub fn named_vk(name: &str) -> Option<(u16, bool)> {
    let n = name.trim().to_ascii_lowercase();
    let n = n.as_str();
    if let Some(num) = n.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&num) {
            return Some((0x70 + num - 1, false));
        }
    }
    if let Some(num) = n
        .strip_prefix("numpad")
        .and_then(|d| d.parse::<u16>().ok())
        .filter(|d| *d <= 9)
    {
        return Some((0x60 + num, false));
    }
    let vk = match n {
        "enter" | "return" => (0x0D, false),
        "tab" => (0x09, false),
        "esc" | "escape" => (0x1B, false),
        "space" | "spacebar" => (0x20, false),
        "backspace" | "bs" => (0x08, false),
        "delete" | "del" => (0x2E, true),
        "insert" | "ins" => (0x2D, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "pgup" | "pageup" => (0x21, true),
        "pgdn" | "pagedown" => (0x22, true),
        "up" => (0x26, true),
        "down" => (0x28, true),
        "left" => (0x25, true),
        "right" => (0x27, true),
        "win" | "lwin" => (0x5B, true),
        "rwin" => (0x5C, true),
        "ctrl" | "control" | "lctrl" => (0x11, false),
        "rctrl" => (0xA3, true),
        "shift" | "lshift" => (0x10, false),
        "rshift" => (0xA1, false),
        "alt" | "lalt" => (0x12, false),
        "ralt" => (0xA5, true),
        "capslock" => (0x14, false),
        "numlock" => (0x90, true),
        "scrolllock" => (0x91, false),
        "printscreen" | "prtsc" => (0x2C, true),
        "pause" | "break" => (0x13, false),
        "appskey" | "menu" => (0x5D, true),
        "numpadenter" => (0x0D, true),
        "numpadadd" => (0x6B, false),
        "numpadsub" => (0x6D, false),
        "numpadmult" => (0x6A, false),
        "numpaddiv" => (0x6F, true),
        "numpaddot" => (0x6E, false),
        "volume_up" | "volumeup" => (0xAF, true),
        "volume_down" | "volumedown" => (0xAE, true),
        "volume_mute" | "mute" => (0xAD, true),
        "media_play_pause" | "playpause" => (0xB3, true),
        "media_next" | "nexttrack" => (0xB0, true),
        "media_prev" | "prevtrack" => (0xB1, true),
        "browser_back" => (0xA6, true),
        "browser_forward" => (0xA7, true),
        _ => return None,
    };
    Some(vk)
}

/// Names offered in the editor's key picker.
pub const COMMON_KEYS: &[&str] = &[
    "Enter", "Tab", "Esc", "Space", "Backspace", "Delete", "Insert", "Home", "End", "PgUp",
    "PgDn", "Up", "Down", "Left", "Right", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9",
    "F10", "F11", "F12", "LWin", "AppsKey", "PrintScreen", "CapsLock",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_names() {
        assert_eq!(named_vk("Enter"), Some((0x0D, false)));
        assert_eq!(named_vk("f12"), Some((0x7B, false)));
        assert_eq!(named_vk("F25"), None);
        assert_eq!(named_vk("numpad7"), Some((0x67, false)));
        assert_eq!(named_vk("PGDN"), Some((0x22, true)));
        assert_eq!(named_vk("a"), None);
        for k in COMMON_KEYS {
            assert!(named_vk(k).is_some(), "{k}");
        }
    }
}
