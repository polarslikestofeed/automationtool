mod engine;
mod import_sw;
mod keys;
mod platform;
mod recorder;
mod store;
mod workflow;

use engine::{Engine, Host, Reply, RunEvent};
use std::sync::Arc;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use store::{Settings, Store, WorkflowSummary};
use tauri::menu::{Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use workflow::Workflow;

const TRAY_ID: &str = "main";
/// Passed when Windows starts Keyflow at sign-in: start quietly in the tray.
const STARTUP_ARG: &str = "--minimized";

#[derive(Clone, Debug)]
enum HotkeyAction {
    Stop,
    Continue,
    QuickMenu,
    Run(String),
}

struct AppState {
    store: Mutex<Store>,
    engine: Engine,
    hotkeys: Mutex<HashMap<u32, HotkeyAction>>,
    hotkey_problems: Mutex<Vec<String>>,
    dialog: Mutex<Option<DialogInfo>>,
    reply: Reply,
    recording: std::sync::atomic::AtomicBool,
}

/// What the small dialog window is showing while a workflow waits.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct DialogInfo {
    /// "ask" or "pause"
    kind: &'static str,
    text: String,
    workflow: String,
}

struct AppHost {
    app: AppHandle,
    name: String,
}

impl AppHost {
    fn dialog(&self, kind: &'static str, text: &str, cancelled: &dyn Fn() -> bool) -> Option<Option<String>> {
        let state = self.app.state::<AppState>();
        let previous = platform::foreground();
        state.reply.clear();
        *state.dialog.lock().unwrap() = Some(DialogInfo { kind, text: text.to_string(), workflow: self.name.clone() });
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || show_dialog(&app, kind == "ask"));
        let answer = state.reply.wait(cancelled);
        *state.dialog.lock().unwrap() = None;
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            if let Some(w) = app.get_webview_window("dialog") {
                let _ = w.hide();
            }
        });
        std::thread::sleep(Duration::from_millis(150));
        platform::refocus(previous);
        std::thread::sleep(Duration::from_millis(100));
        answer
    }
}

impl Host for AppHost {
    fn ask(&self, prompt: &str, cancelled: &dyn Fn() -> bool) -> Option<String> {
        self.dialog("ask", prompt, cancelled).flatten()
    }
    fn pause(&self, message: &str, cancelled: &dyn Fn() -> bool) -> bool {
        matches!(self.dialog("pause", message, cancelled), Some(Some(_)))
    }
    fn load(&self, id: &str) -> Result<Workflow, String> {
        self.app.state::<AppState>().store.lock().unwrap().read(id)
    }
}

fn show_dialog(app: &AppHandle, ask: bool) {
    let window = match app.get_webview_window("dialog") {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, "dialog", WebviewUrl::App("index.html?view=dialog".into()))
            .title("Workflow")
            .inner_size(380.0, 190.0)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build()
        {
            Ok(w) => w,
            Err(_) => return,
        },
    };
    if ask {
        let _ = window.center();
    } else if let Ok(Some(m)) = window.current_monitor().or_else(|_| app.primary_monitor()) {
        // Bottom-right corner, out of the way of manual work.
        let (size, pos) = (m.size(), m.position());
        let scale = m.scale_factor();
        let (w, h) = ((380.0 * scale) as i32, (190.0 * scale) as i32);
        let margin = (24.0 * scale) as i32;
        let x = pos.x + size.width as i32 - w - margin;
        let y = pos.y + size.height as i32 - h - margin * 3;
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = window.emit("dialog-changed", ());
    let _ = window.show();
    if ask {
        let _ = window.set_focus();
    }
}

type Res<T> = Result<T, String>;

// ---------------- running ----------------

fn start_run(app: &AppHandle, name: String, wf: Workflow) -> Res<()> {
    let state = app.state::<AppState>();
    let handle = app.clone();
    let host = Arc::new(AppHost { app: app.clone(), name: name.clone() });
    state.engine.start(name, wf, host, move |ev| {
        if let RunEvent::Finished { name, error: Some(err), .. } = &ev {
            let _ = handle
                .notification()
                .builder()
                .title(format!("Keyflow: {name} stopped"))
                .body(err)
                .show();
        }
        let _ = handle.emit("run-event", ev);
        rebuild_tray(&handle);
    })?;
    rebuild_tray(app);
    Ok(())
}

fn run_by_id(app: &AppHandle, id: &str) -> Res<()> {
    let state = app.state::<AppState>();
    let (name, wf) = {
        let store = state.store.lock().unwrap();
        (display_name(id), store.read(id)?)
    };
    start_run(app, name, wf)
}

fn display_name(id: &str) -> String {
    id.trim_end_matches(".json").to_string()
}

// ---------------- hotkeys & tray ----------------

/// Re-register every global hotkey from settings and workflow files.
fn refresh_hotkeys(app: &AppHandle) {
    let state = app.state::<AppState>();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let (settings, list) = {
        let store = state.store.lock().unwrap();
        (store.settings.clone(), store.list())
    };
    let mut wanted: Vec<(String, HotkeyAction, String)> = vec![
        (settings.stop_hotkey.clone(), HotkeyAction::Stop, "Stop hotkey".into()),
        (settings.continue_hotkey.clone(), HotkeyAction::Continue, "Continue hotkey".into()),
        (settings.menu_hotkey.clone(), HotkeyAction::QuickMenu, "Quick menu hotkey".into()),
    ];
    for w in &list {
        if let Some(h) = &w.hotkey {
            wanted.push((h.clone(), HotkeyAction::Run(w.id.clone()), w.name.clone()));
        }
    }

    let mut map = HashMap::new();
    let mut owners: HashMap<u32, String> = HashMap::new();
    let mut problems = Vec::new();
    for (text, action, owner) in wanted {
        if text.trim().is_empty() {
            continue;
        }
        let shortcut: Shortcut = match text.parse() {
            Ok(s) => s,
            Err(e) => {
                problems.push(format!("{owner}: \"{text}\" isn't a valid hotkey ({e})"));
                continue;
            }
        };
        if let Some(first) = owners.get(&shortcut.id()) {
            problems.push(format!("{owner}: {text} is already used by {first}"));
            continue;
        }
        match gs.register(shortcut) {
            Ok(()) => {
                owners.insert(shortcut.id(), owner);
                map.insert(shortcut.id(), action);
            }
            Err(e) => problems.push(format!(
                "{owner}: couldn't register {text}; another app may be using it ({e})"
            )),
        }
    }
    *state.hotkeys.lock().unwrap() = map;
    *state.hotkey_problems.lock().unwrap() = problems.clone();
    let _ = app.emit("hotkey-problems", problems);
}

/// Stop, Continue and the quick menu act on key press. Workflows start on key
/// release, so the hotkey's own keys don't mix with the workflow's keystrokes.
fn on_hotkey(app: &AppHandle, shortcut: &Shortcut, pressed: bool) {
    let state = app.state::<AppState>();
    let action = state.hotkeys.lock().unwrap().get(&shortcut.id()).cloned();
    let on_release = matches!(action, Some(HotkeyAction::Run(_)));
    if pressed == on_release {
        return;
    }
    match action {
        Some(HotkeyAction::Stop) => stop_everything(app),
        Some(HotkeyAction::Continue) => {
            let pausing = matches!(&*state.dialog.lock().unwrap(), Some(d) if d.kind == "pause");
            if pausing {
                state.reply.set(Some(String::new()));
            }
        }
        Some(HotkeyAction::QuickMenu) => show_quick_menu(app),
        Some(HotkeyAction::Run(id)) => {
            if state.engine.is_running() {
                // Pressing a workflow's hotkey while something runs stops it.
                state.engine.stop();
            } else if let Err(e) = run_by_id(app, &id) {
                let _ = app.notification().builder().title("Keyflow").body(e).show();
            }
        }
        None => {}
    }
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let list = state.store.lock().unwrap().list();
    let running = state.engine.is_running() || state.recording.load(std::sync::atomic::Ordering::SeqCst);

    let mut runs = SubmenuBuilder::new(app, "Run workflow");
    if list.is_empty() {
        runs = runs.item(&MenuItem::with_id(app, "none", "(no workflows yet)", false, None::<&str>)?);
    }
    for w in list.iter().filter(|w| w.error.is_none()) {
        let label = match &w.hotkey {
            Some(h) => format!("{}\t{}", w.name, h),
            None => w.name.clone(),
        };
        runs = runs.item(&MenuItem::with_id(app, format!("run:{}", w.id), label, true, None::<&str>)?);
    }
    MenuBuilder::new(app)
        .item(&MenuItem::with_id(app, "open", "Open Keyflow", true, None::<&str>)?)
        .item(&MenuItem::with_id(app, "quick", "Quick menu", true, None::<&str>)?)
        .separator()
        .item(&runs.build()?)
        .item(&MenuItem::with_id(app, "stop", "Stop running workflow", running, None::<&str>)?)
        .separator()
        .item(&MenuItem::with_id(app, "folder", "Open workflows folder", true, None::<&str>)?)
        .item(&MenuItem::with_id(app, "quit", "Quit Keyflow", true, None::<&str>)?)
        .build()
}

fn rebuild_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => show_main(app),
        "quick" => show_quick_menu(app),
        "stop" => stop_everything(app),
        "folder" => {
            let dir = app.state::<AppState>().store.lock().unwrap().dir().to_path_buf();
            let _ = platform::shell_open(&dir.to_string_lossy(), "");
        }
        "quit" => app.exit(0),
        other => {
            if let Some(wid) = other.strip_prefix("run:") {
                // Give the menu a moment to close so focus returns to the
                // window the user was in.
                let app = app.clone();
                let wid = wid.to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    if let Err(e) = run_by_id(&app, &wid) {
                        let _ = app.notification().builder().title("Keyflow").body(e).show();
                    }
                });
            }
        }
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn show_quick_menu(app: &AppHandle) {
    let window = match app.get_webview_window("quick") {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, "quick", WebviewUrl::App("index.html?view=quick".into()))
            .title("Keyflow quick menu")
            .inner_size(460.0, 380.0)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .center()
            .visible(false)
            .build()
        {
            Ok(w) => w,
            Err(_) => return,
        },
    };
    let _ = window.emit("quick-menu-opened", ());
    let _ = window.center();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Notice workflow files added, edited or deleted outside Keyflow (checked
/// every two seconds) and reload hotkeys, the tray and the editor list.
fn watch_workflows(app: AppHandle) {
    std::thread::spawn(move || {
        let sig = || app.state::<AppState>().store.lock().unwrap().signature();
        let mut last = sig();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = sig();
            if now != last {
                last = now;
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    refresh_hotkeys(&a);
                    rebuild_tray(&a);
                    let _ = a.emit("workflows-changed", ());
                });
            }
        }
    });
}

// ---------------- recording ----------------

fn stop_everything(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.recording.load(std::sync::atomic::Ordering::SeqCst) {
        finish_recording(app);
    } else {
        state.engine.stop();
    }
}

fn begin_recording(app: &AppHandle) -> Res<()> {
    use std::sync::atomic::Ordering;
    let state = app.state::<AppState>();
    if state.engine.is_running() {
        return Err("Stop the running workflow before recording".into());
    }
    if state.recording.swap(true, Ordering::SeqCst) {
        return Err("Already recording".into());
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
    show_recorder(app);
    if let Err(e) = platform::start_recording() {
        state.recording.store(false, Ordering::SeqCst);
        hide_window(app, "recorder");
        show_main(app);
        return Err(e);
    }
    rebuild_tray(app);
    // Notice if recording ends by itself (time limit).
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let state = app.state::<AppState>();
        if !state.recording.load(Ordering::SeqCst) {
            break;
        }
        if !platform::is_recording() {
            finish_recording(&app);
            break;
        }
    });
    Ok(())
}

/// Remove the hooks, turn what was recorded into steps and hand them to the
/// editor.
fn finish_recording(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.recording.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let events = platform::stop_recording();
    let stop_hotkey = state.store.lock().unwrap().settings.stop_hotkey.clone();
    let steps = recorder::to_steps(&events, &recorder::Options { stop_hotkey, min_wait_ms: 1000 });
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        hide_window(&a, "recorder");
        show_main(&a);
        let _ = a.emit("recording-finished", steps);
        rebuild_tray(&a);
    });
}

fn hide_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.hide();
    }
}

fn show_recorder(app: &AppHandle) {
    let window = match app.get_webview_window("recorder") {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, "recorder", WebviewUrl::App("index.html?view=recorder".into()))
            .title("Keyflow is recording")
            .inner_size(380.0, 54.0)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(false)
            .build()
        {
            Ok(w) => w,
            Err(_) => return,
        },
    };
    if let Ok(Some(m)) = window.current_monitor().or_else(|_| app.primary_monitor()) {
        // Top centre of the screen.
        let scale = m.scale_factor();
        let w = (380.0 * scale) as i32;
        let x = m.position().x + (m.size().width as i32 - w) / 2;
        let y = m.position().y + (12.0 * scale) as i32;
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = window.show();
}

// Async so the indicator window can be created without blocking the main
// thread (sync commands that create windows deadlock on Windows).
#[tauri::command]
async fn start_recording(app: AppHandle) -> Res<()> {
    begin_recording(&app)
}

#[tauri::command]
fn stop_recording(app: AppHandle) {
    finish_recording(&app);
}

// ---------------- commands ----------------

#[tauri::command]
fn list_workflows(state: State<AppState>) -> Vec<WorkflowSummary> {
    state.store.lock().unwrap().list()
}

#[tauri::command]
fn get_workflow(state: State<AppState>, id: String) -> Res<Workflow> {
    state.store.lock().unwrap().read(&id)
}

#[tauri::command]
fn save_workflow(app: AppHandle, state: State<AppState>, id: String, workflow: Workflow) -> Res<()> {
    state.store.lock().unwrap().write(&id, &workflow)?;
    refresh_hotkeys(&app);
    rebuild_tray(&app);
    Ok(())
}

#[tauri::command]
fn create_workflow(app: AppHandle, state: State<AppState>, name: String) -> Res<String> {
    let id = {
        let store = state.store.lock().unwrap();
        let id = store.free_id(&name);
        store.write(&id, &Workflow::default_v1())?;
        id
    };
    rebuild_tray(&app);
    Ok(id)
}

#[tauri::command]
fn rename_workflow(app: AppHandle, state: State<AppState>, id: String, name: String) -> Res<String> {
    let new_id = {
        let store = state.store.lock().unwrap();
        let new_id = store.free_id(&name);
        store.rename(&id, &new_id)?;
        new_id
    };
    refresh_hotkeys(&app);
    rebuild_tray(&app);
    Ok(new_id)
}

#[tauri::command]
fn delete_workflow(app: AppHandle, state: State<AppState>, id: String) -> Res<()> {
    state.store.lock().unwrap().delete(&id)?;
    refresh_hotkeys(&app);
    rebuild_tray(&app);
    Ok(())
}

/// Run what's in the editor (saved or not). The main window is minimized
/// first so keystrokes go to the window behind it.
#[tauri::command]
async fn run_draft(app: AppHandle, name: String, workflow: Workflow) -> Res<()> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
    tokio_sleep(300).await;
    start_run(&app, name, workflow)
}

#[tauri::command]
async fn run_workflow(app: AppHandle, id: String) -> Res<()> {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
    tokio_sleep(200).await;
    run_by_id(&app, &id)
}

#[tauri::command]
fn get_dialog(state: State<AppState>) -> Option<DialogInfo> {
    state.dialog.lock().unwrap().clone()
}

/// The dialog's answer: a value (or "" to continue a pause), or null to stop.
#[tauri::command]
fn answer_dialog(state: State<AppState>, value: Option<String>) {
    if state.dialog.lock().unwrap().is_some() {
        state.reply.set(value);
    }
}

#[tauri::command]
fn stop_workflow(state: State<AppState>) {
    state.engine.stop();
}

#[tauri::command]
fn is_running(state: State<AppState>) -> bool {
    state.engine.is_running()
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.store.lock().unwrap().settings.clone()
}

#[tauri::command]
fn set_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Res<()> {
    {
        let mut store = state.store.lock().unwrap();
        std::fs::create_dir_all(&settings.workflows_dir).map_err(|e| e.to_string())?;
        store.settings = settings;
        store.save_settings()?;
    }
    refresh_hotkeys(&app);
    rebuild_tray(&app);
    Ok(())
}

#[tauri::command]
fn hotkey_problems(state: State<AppState>) -> Vec<String> {
    state.hotkey_problems.lock().unwrap().clone()
}

#[tauri::command]
fn reload(app: AppHandle) {
    refresh_hotkeys(&app);
    rebuild_tray(&app);
}

#[tauri::command]
fn list_windows() -> Vec<platform::WindowInfo> {
    platform::list_windows()
}

#[tauri::command]
fn key_names() -> Vec<&'static str> {
    keys::COMMON_KEYS.to_vec()
}

#[tauri::command]
fn check_key(key: String) -> Res<()> {
    platform::resolve_key(&key).map(|_| ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Capture {
    screen_x: i32,
    screen_y: i32,
    window_x: i32,
    window_y: i32,
    window: Option<platform::WindowInfo>,
}

/// Minimize, wait `seconds` while the user points at something, then read
/// the cursor position and the active window.
#[tauri::command]
async fn capture(app: AppHandle, seconds: u64) -> Capture {
    let main = app.get_webview_window("main");
    if let Some(w) = &main {
        let _ = w.minimize();
    }
    tokio_sleep(seconds.min(10) * 1000).await;
    let (sx, sy) = platform::cursor_pos();
    let (ox, oy) = platform::active_window_origin().unwrap_or((0, 0));
    let window = platform::active_window_info();
    if let Some(w) = &main {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    Capture { screen_x: sx, screen_y: sy, window_x: sx - ox, window_y: sy - oy, window }
}

#[tauri::command]
fn import_sw(app: AppHandle, state: State<AppState>, paths: Vec<String>) -> Res<Vec<String>> {
    let mut ids = Vec::new();
    {
        let store = state.store.lock().unwrap();
        for p in paths {
            let path = std::path::Path::new(&p);
            let text = std::fs::read_to_string(path).map_err(|e| format!("{p}: {e}"))?;
            let value: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("{p}: not an old .sw workflow file ({e})"))?;
            let wf = import_sw::convert(&value);
            let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let id = store.free_id(&name);
            store.write(&id, &wf)?;
            ids.push(id);
        }
    }
    refresh_hotkeys(&app);
    rebuild_tray(&app);
    Ok(ids)
}

#[tauri::command]
fn open_workflows_folder(state: State<AppState>) -> Res<()> {
    let dir = state.store.lock().unwrap().dir().to_path_buf();
    platform::shell_open(&dir.to_string_lossy(), "")
}

async fn tokio_sleep(ms: u64) {
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms)))
        .await
        .ok();
}

// ---------------- app ----------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    on_hotkey(app, shortcut, event.state() == ShortcutState::Pressed);
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![STARTUP_ARG]),
        ))
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            app.manage(AppState {
                store: Mutex::new(Store::load(config_dir)),
                engine: Engine::default(),
                hotkeys: Mutex::new(HashMap::new()),
                hotkey_problems: Mutex::new(Vec::new()),
                dialog: Mutex::new(None),
                reply: Reply::default(),
                recording: Default::default(),
            });

            let handle = app.handle().clone();
            let menu = build_tray_menu(&handle)?;
            TrayIconBuilder::with_id(TRAY_ID)
                .icon(app.default_window_icon().cloned().expect("app icon"))
                .tooltip("Keyflow")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            refresh_hotkeys(&handle);
            if !std::env::args().any(|a| a == STARTUP_ARG) {
                show_main(&handle);
            }
            watch_workflows(handle.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                // Closing the editor keeps Keyflow running in the tray.
                tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                // The quick menu disappears when it loses focus.
                tauri::WindowEvent::Focused(false) if window.label() == "quick" => {
                    let _ = window.hide();
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_workflows,
            get_workflow,
            save_workflow,
            create_workflow,
            rename_workflow,
            delete_workflow,
            run_draft,
            run_workflow,
            stop_workflow,
            start_recording,
            stop_recording,
            get_dialog,
            answer_dialog,
            is_running,
            get_settings,
            set_settings,
            hotkey_problems,
            reload,
            list_windows,
            key_names,
            check_key,
            capture,
            import_sw,
            open_workflows_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Keyflow");
}
