use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct WindowInfo {
    pub title: String,
    pub exe: String,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

/// Stand-ins so the crate builds and its tests run on other systems.
/// Keyflow only automates Windows.
#[cfg(not(windows))]
mod other {
    use super::WindowInfo;
    use std::time::Duration;

    const MSG: &str = "Keyflow can only run workflows on Windows";

    pub fn resolve_key(name: &str) -> Result<(u16, bool, bool), String> {
        crate::keys::named_vk(name)
            .map(|(vk, ext)| (vk, ext, false))
            .or_else(|| (name.chars().count() == 1).then_some((0, false, false)))
            .ok_or_else(|| format!("Unknown key: {name}"))
    }
    pub fn press_key(_: &str, _: bool, _: bool, _: bool, _: bool) -> Result<(), String> {
        Err(MSG.into())
    }
    pub fn type_char(_: char) {}
    pub fn key_event(_: &str, _: bool) -> Result<(), String> {
        Err(MSG.into())
    }
    pub fn mouse_left(_: bool) {}
    pub fn start_recording() -> Result<(), String> {
        Err(MSG.into())
    }
    pub fn stop_recording() -> Vec<crate::recorder::Ev> {
        Vec::new()
    }
    pub fn is_recording() -> bool {
        false
    }
    pub fn foreground() -> isize {
        0
    }
    pub fn refocus(_: isize) {}
    pub fn window_exists(_: &str) -> bool {
        false
    }
    pub fn active_window_matches(_: &str) -> bool {
        false
    }
    pub fn get_clipboard() -> Option<String> {
        None
    }
    pub fn set_clipboard(_: &str) -> Result<(), String> {
        Err(MSG.into())
    }
    pub fn local_datetime() -> (u16, u16, u16, u16, u16, u16) {
        (1970, 1, 1, 0, 0, 0)
    }
    pub fn move_cursor(_: i32, _: i32) {}
    pub fn cursor_pos() -> (i32, i32) {
        (0, 0)
    }
    pub fn click(_: &str, _: u32) {}
    pub fn list_windows() -> Vec<WindowInfo> {
        Vec::new()
    }
    pub fn focus_window(_: &str, _: Duration, _: &dyn Fn() -> bool) -> Result<(), String> {
        Err(MSG.into())
    }
    pub fn active_window_origin() -> Option<(i32, i32)> {
        None
    }
    pub fn active_window_info() -> Option<WindowInfo> {
        None
    }
    pub fn shell_open(_: &str, _: &str) -> Result<(), String> {
        Err(MSG.into())
    }
}
#[cfg(not(windows))]
pub use other::*;
