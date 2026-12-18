//! Runs workflows on a background thread, one at a time.

use crate::platform;
use crate::workflow::{ClickButton, RelativeTo, Step, Workflow};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum RunEvent {
    Started { name: String },
    Step { name: String, index: usize },
    Finished { name: String, error: Option<String>, stopped: bool },
}

#[derive(Default, Clone)]
pub struct Engine {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl Engine {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Start a run. Returns an error if one is already running.
    pub fn start(
        &self,
        name: String,
        wf: Workflow,
        on_event: impl Fn(RunEvent) + Send + 'static,
    ) -> Result<(), String> {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("A workflow is already running".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        let me = self.clone();
        thread::spawn(move || {
            on_event(RunEvent::Started { name: name.clone() });
            let result = me.run(&name, &wf, &on_event);
            let stopped = me.cancelled();
            me.running.store(false, Ordering::SeqCst);
            on_event(RunEvent::Finished { name, error: result.err(), stopped });
        });
        Ok(())
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Sleep in small slices so Stop takes effect quickly.
    fn sleep(&self, d: Duration) {
        let end = Instant::now() + d;
        while !self.cancelled() {
            let now = Instant::now();
            if now >= end {
                break;
            }
            thread::sleep((end - now).min(Duration::from_millis(25)));
        }
    }

    fn run(&self, name: &str, wf: &Workflow, on_event: &dyn Fn(RunEvent)) -> Result<(), String> {
        // Triggered by a hotkey, the user may still be holding Ctrl/Alt/etc.
        // Wait for them to let go so they don't combine with our keystrokes.
        let wait_start = Instant::now();
        while platform::modifiers_held() && wait_start.elapsed() < Duration::from_millis(1500) {
            self.sleep(Duration::from_millis(20));
        }
        platform::release_modifiers();

        let cancelled = || self.cancelled();
        if let Some(w) = wf.window() {
            platform::focus_window(w, Duration::from_secs(5), &cancelled)?;
        }
        let delay = Duration::from_millis(wf.delay_ms);
        for (index, step) in wf.steps.iter().enumerate() {
            if self.cancelled() {
                return Ok(());
            }
            on_event(RunEvent::Step { name: name.to_string(), index });
            self.exec(step, delay)
                .map_err(|e| format!("Step {}: {e}", index + 1))?;
            if !matches!(step, Step::Comment { .. } | Step::Legacy { .. }) {
                self.sleep(delay);
            }
        }
        Ok(())
    }

    fn exec(&self, step: &Step, delay: Duration) -> Result<(), String> {
        match step {
            Step::Run { path, args } => platform::shell_open(path.trim(), args.trim()),
            Step::OpenUrl { url } => {
                let url = url.trim();
                let url = if url.contains("://") || url.starts_with("mailto:") {
                    url.to_string()
                } else {
                    format!("https://{url}")
                };
                platform::shell_open(&url, "")
            }
            Step::Key { key, ctrl, shift, alt, win, repeat } => {
                for i in 0..(*repeat).max(1) {
                    if self.cancelled() {
                        break;
                    }
                    if i > 0 {
                        self.sleep(delay.max(Duration::from_millis(10)));
                    }
                    platform::press_key(key, *ctrl, *shift, *alt, *win)?;
                }
                Ok(())
            }
            Step::Text { text } => {
                for c in text.chars() {
                    if self.cancelled() {
                        break;
                    }
                    platform::type_char(c);
                    thread::sleep(Duration::from_millis(2));
                }
                Ok(())
            }
            Step::Wait { seconds } => {
                self.sleep(Duration::from_secs_f64(seconds.max(0.0)));
                Ok(())
            }
            Step::FocusWindow { window, timeout } => {
                let cancelled = || self.cancelled();
                platform::focus_window(window, Duration::from_secs_f64(timeout.max(0.0)), &cancelled)
            }
            Step::Click { button, x, y, relative_to } => {
                let (ox, oy) = match relative_to {
                    RelativeTo::Window => platform::active_window_origin()
                        .ok_or("No active window to click in")?,
                    RelativeTo::Screen => (0, 0),
                };
                platform::move_cursor(ox + x, oy + y);
                thread::sleep(Duration::from_millis(30));
                let (name, clicks) = match button {
                    ClickButton::Left => ("left", 1),
                    ClickButton::Double => ("left", 2),
                    ClickButton::Right => ("right", 1),
                    ClickButton::Middle => ("middle", 1),
                };
                platform::click(name, clicks);
                Ok(())
            }
            Step::Comment { .. } | Step::Legacy { .. } => Ok(()),
        }
    }
}
