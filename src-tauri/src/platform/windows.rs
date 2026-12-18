//! Windows input, window and shell calls.

use super::WindowInfo;
use crate::keys::named_vk;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::{mem, ptr, thread, time::Duration};
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{
    GetProcessId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetCursorPos, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER,
    SW_RESTORE, SW_SHOWNORMAL, WS_EX_TOOLWINDOW,
};

const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
const VK_RETURN: u16 = 0x0D;
const VK_TAB: u16 = 0x09;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), mem::size_of::<INPUT>() as i32);
    }
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn vk_event(vk: u16, extended: bool, down: bool) -> INPUT {
    let mut flags = 0;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    key_input(vk, 0, flags)
}

/// Resolve a key name to (vk, extended, needs_shift).
pub fn resolve_key(name: &str) -> Result<(u16, bool, bool), String> {
    if let Some((vk, ext)) = named_vk(name) {
        return Ok((vk, ext, false));
    }
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let mut buf = [0u16; 2];
        if c.encode_utf16(&mut buf).len() == 1 {
            let r = unsafe { VkKeyScanW(buf[0]) };
            if r != -1 {
                let vk = (r as u16) & 0xFF;
                let shift = (r as u16 >> 8) & 1 == 1;
                // A plain letter written in upper case means "the letter key";
                // the user adds Shift explicitly if they want it.
                let shift = shift && !c.is_ascii_alphabetic();
                return Ok((vk, false, shift));
            }
        }
    }
    Err(format!("Unknown key: {name}"))
}

/// Press (down = true) or release a single key.
pub fn key_event(name: &str, down: bool) -> Result<(), String> {
    let (vk, ext, _) = resolve_key(name)?;
    send(&[vk_event(vk, ext, down)]);
    Ok(())
}

pub fn press_key(name: &str, ctrl: bool, shift: bool, alt: bool, win: bool) -> Result<(), String> {
    let (vk, ext, needs_shift) = resolve_key(name)?;
    let mods: Vec<u16> = [
        (ctrl, VK_CONTROL),
        (shift || needs_shift, VK_SHIFT),
        (alt, VK_MENU),
        (win, VK_LWIN),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, vk)| *vk)
    .collect();
    let mut inputs = Vec::new();
    for m in &mods {
        inputs.push(vk_event(*m, *m == VK_LWIN, true));
    }
    inputs.push(vk_event(vk, ext, true));
    inputs.push(vk_event(vk, ext, false));
    for m in mods.iter().rev() {
        inputs.push(vk_event(*m, *m == VK_LWIN, false));
    }
    send(&inputs);
    Ok(())
}

/// Type one character as Unicode input (layout independent).
pub fn type_char(c: char) {
    match c {
        '\r' => {}
        '\n' => send(&[vk_event(VK_RETURN, false, true), vk_event(VK_RETURN, false, false)]),
        '\t' => send(&[vk_event(VK_TAB, false, true), vk_event(VK_TAB, false, false)]),
        _ => {
            let mut buf = [0u16; 2];
            let units = c.encode_utf16(&mut buf);
            let mut inputs = Vec::new();
            for u in units.iter() {
                inputs.push(key_input(0, *u, KEYEVENTF_UNICODE));
            }
            for u in units.iter() {
                inputs.push(key_input(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
            send(&inputs);
        }
    }
}

fn mouse(flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

pub fn move_cursor(x: i32, y: i32) {
    unsafe {
        SetCursorPos(x, y);
    }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// button: "left" | "right" | "middle"; clicks: 1 or 2.
pub fn click(button: &str, clicks: u32) {
    let (down, up) = match button {
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    for i in 0..clicks {
        if i > 0 {
            thread::sleep(Duration::from_millis(40));
        }
        send(&[mouse(down), mouse(up)]);
    }
}

pub fn mouse_left(down: bool) {
    send(&[mouse(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP })]);
}

pub fn modifiers_held() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|vk| unsafe { GetAsyncKeyState(*vk as i32) } < 0)
}

pub fn release_modifiers() {
    let inputs: Vec<INPUT> = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .filter(|vk| unsafe { GetAsyncKeyState(**vk as i32) } < 0)
        .map(|vk| vk_event(*vk, *vk == VK_LWIN || *vk == VK_RWIN, false))
        .collect();
    if !inputs.is_empty() {
        send(&inputs);
    }
}

// ---------- windows ----------

fn title_of(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid
}

fn exe_of_pid(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }
}

fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        IsWindowVisible(hwnd) != 0
            && GetWindowTextLengthW(hwnd) > 0
            && GetWindow(hwnd, GW_OWNER).is_null()
            && (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW) == 0
    }
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam as *mut Vec<HWND>);
    if is_app_window(hwnd) {
        out.push(hwnd);
    }
    1
}

fn top_windows() -> Vec<HWND> {
    let mut out: Vec<HWND> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), &mut out as *mut Vec<HWND> as LPARAM);
    }
    out
}

pub fn list_windows() -> Vec<WindowInfo> {
    let own = std::process::id();
    top_windows()
        .into_iter()
        .filter_map(|h| {
            let pid = pid_of(h);
            (pid != own).then(|| WindowInfo { title: title_of(h), exe: exe_of_pid(pid) })
        })
        .collect()
}

/// Match a window by `name.exe` (exact, case-insensitive) or by title
/// substring (case-insensitive), in Z-order, skipping our own windows.
fn find(query: &str) -> Option<HWND> {
    let own = std::process::id();
    top_windows().into_iter().find(|h| pid_of(*h) != own && matches(*h, query))
}

fn bring_to_front(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if GetForegroundWindow() == hwnd {
            return true;
        }
        // Windows only lets the process that last received input change the
        // foreground window. A synthetic Alt tap counts as input from us.
        send(&[vk_event(VK_MENU, false, true), vk_event(VK_MENU, false, false)]);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        for _ in 0..20 {
            if GetForegroundWindow() == hwnd {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }
        GetForegroundWindow() == hwnd
    }
}

fn matches(hwnd: HWND, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return false;
    }
    if q.ends_with(".exe") {
        exe_of_pid(pid_of(hwnd)).to_lowercase() == q
    } else {
        title_of(hwnd).to_lowercase().contains(&q)
    }
}

pub fn window_exists(query: &str) -> bool {
    find(query).is_some()
}

pub fn active_window_matches(query: &str) -> bool {
    let h = unsafe { GetForegroundWindow() };
    !h.is_null() && matches(h, query)
}

pub fn get_clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub fn set_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if text.is_empty() {
        cb.clear().map_err(|e| e.to_string())
    } else {
        cb.set_text(text.to_string()).map_err(|e| e.to_string())
    }
}

/// (year, month, day, hour, minute, second) in local time.
pub fn local_datetime() -> (u16, u16, u16, u16, u16, u16) {
    let mut t: SYSTEMTIME = unsafe { mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Find and focus a window, polling until `deadline` passes or `cancelled`.
pub fn focus_window(
    query: &str,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let start = std::time::Instant::now();
    loop {
        if cancelled() {
            return Ok(());
        }
        if let Some(h) = find(query) {
            if bring_to_front(h) {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            return Err(format!("Couldn't find or focus a window matching \"{query}\""));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Handle of the active window, to give focus back to later.
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

pub fn refocus(handle: isize) {
    let h = handle as HWND;
    if !h.is_null() {
        bring_to_front(h);
    }
}

/// Top-left corner of the active window.
pub fn active_window_origin() -> Option<(i32, i32)> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return None;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        (GetWindowRect(h, &mut r) != 0).then_some((r.left, r.top))
    }
}

pub fn active_window_info() -> Option<WindowInfo> {
    unsafe {
        let h = GetForegroundWindow();
        (!h.is_null()).then(|| WindowInfo { title: title_of(h), exe: exe_of_pid(pid_of(h)) })
    }
}

// ---------- shell ----------

/// Open a program, file, folder or URL. Waits briefly for a launched
/// program's window and brings it to the front.
pub fn shell_open(target: &str, args: &str) -> Result<(), String> {
    let file = wide(target);
    let params = wide(args);
    let verb = wide("open");
    let mut info: SHELLEXECUTEINFOW = unsafe { mem::zeroed() };
    info.cbSize = mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = if args.is_empty() { ptr::null() } else { params.as_ptr() };
    info.nShow = SW_SHOWNORMAL;
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        return Err(format!("Couldn't open {target}"));
    }
    if !info.hProcess.is_null() {
        let pid = unsafe { GetProcessId(info.hProcess) };
        unsafe {
            CloseHandle(info.hProcess);
        }
        for _ in 0..30 {
            if let Some(h) = top_windows().into_iter().find(|h| pid_of(*h) == pid) {
                bring_to_front(h);
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}
