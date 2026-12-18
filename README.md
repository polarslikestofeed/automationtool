# Keyflow

A personal Windows app for building and running repetitive workflows fast. You make a list of steps (press keys, type text, click, wait, focus a window, run a program, open a URL) and run it from a global hotkey, the tray icon, or a quick-search menu.

It's a Tauri 2 app with a Rust engine that calls the Windows APIs directly. It works fully offline: no analytics, no update checks, no server.

## Using it

- **New workflow**: click *+ New workflow*, add steps, then save with Ctrl+S. *Run* (F5) minimizes Keyflow and plays the steps into the window behind it.
- **Hotkeys**: click the *Hotkey* box and press a combination. Pressing a workflow's hotkey while any workflow is running stops it.
- **Stop**: press `Ctrl+Alt+Escape` (you can change this in Settings) to stop whatever is running.
- **Quick menu**: press `Ctrl+Alt+Space` (also changeable), type to filter, and press Enter to run.
- **Tray**: closing the window keeps Keyflow in the tray. Right-click the tray icon to run workflows or quit.
- **Old workflows**: *Import old .sw files* converts files from the old app. Steps the new app doesn't support yet (if, repeat, prompts, sub-workflows, drag, hold/release, wait-for-keypress) are kept as greyed-out "Old step" entries and skipped when the workflow runs.

Workflows are plain JSON files in `Documents\Keyflow Workflows` (you can change this in Settings), one file per workflow. The file name is the workflow's name.

### Workflow file format (version 1)

```json
{
  "version": 1,
  "hotkey": "Ctrl+Alt+K",
  "window": "notepad.exe",
  "delayMs": 50,
  "steps": [
    { "type": "run", "path": "C:\\Windows\\notepad.exe", "args": "" },
    { "type": "text", "text": "Hello\nWorld" },
    { "type": "key", "key": "s", "ctrl": true, "shift": false, "alt": false, "win": false, "repeat": 1 },
    { "type": "wait", "seconds": 0.5 },
    { "type": "focusWindow", "window": "Untitled", "timeout": 5 },
    { "type": "click", "button": "left", "x": 120, "y": 80, "relativeTo": "window" },
    { "type": "openUrl", "url": "example.com" },
    { "type": "comment", "text": "notes" }
  ]
}
```

- `window` (and `focusWindow`) matches a window whose title contains the text (case-insensitive), or the program when the text ends in `.exe`.
- Key names: single characters (`a`, `7`, `;`) or `Enter`, `Tab`, `Esc`, `Space`, `Backspace`, `Delete`, `Home`, `End`, `PgUp`, `PgDn`, `Up`/`Down`/`Left`/`Right`, `F1`–`F24`, `LWin`, `AppsKey`, `PrintScreen`, `Numpad0`–`Numpad9`, media and volume keys.
- Clicks with `relativeTo: "window"` are measured from the top-left corner of the active window. Use the *Pick (3s)* button to capture a position.

## Developing

You'll need Windows, [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) (WebView2 and the MSVC build tools).

```
npm install
npm run tauri dev      # run with hot reload
npm run tauri build    # installer in src-tauri/target/release/bundle/nsis
cd src-tauri && cargo test
```

Every push builds on GitHub Actions. Each run has two downloads:

- **Keyflow-portable**: a `Keyflow` folder with `Keyflow.exe` and a `Keyflow Workflows` folder. No install is needed. Run it from anywhere, including a USB stick. Because the `Keyflow Workflows` folder sits next to the exe, settings and workflows are stored there too, not in your user profile.
- **Keyflow-installer**: a per-user installer that adds Start menu shortcuts.

Both need Microsoft Edge WebView2, which is built into Windows 10 and 11.

### Layout

- `src/`: the React + TypeScript editor and the quick menu
- `src-tauri/src/engine.rs`: runs workflows on a background thread, with stop support
- `src-tauri/src/platform/windows.rs`: SendInput, window focus, clicks, ShellExecute
- `src-tauri/src/workflow.rs`: the file format
- `src-tauri/src/import_sw.rs`: the old `.sw` converter
- `src-tauri/src/store.rs`: settings and the workflows folder
- `src-tauri/src/lib.rs`: Tauri commands, global hotkeys, tray and quick menu

## Roadmap

- **Milestone 2**: if/else on clipboard, window or variables; repeat; prompt for a value and type it; run another workflow; wait for a keypress; drag; hold and release keys; type the clipboard. Also convert the matching old steps.
- **Later**: record a workflow from your actions, per-app workflow lists, and step drag-and-drop.
