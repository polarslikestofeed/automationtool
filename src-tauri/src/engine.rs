//! Runs workflows on a background thread, one at a time.

use crate::platform;
use crate::workflow::{ClickButton, Condition, Op, RelativeTo, Step, Subject, Workflow};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_NESTING: usize = 16;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum RunEvent {
    Started { name: String },
    Step { name: String, index: usize },
    Finished { name: String, error: Option<String>, stopped: bool },
}

/// What the engine needs from the app around it.
pub trait Host: Send + Sync + 'static {
    /// Ask the user for a value. `None` means they cancelled.
    fn ask(&self, prompt: &str, cancelled: &dyn Fn() -> bool) -> Option<String>;
    /// Show a message and wait. `false` means the user chose to stop.
    fn pause(&self, message: &str, cancelled: &dyn Fn() -> bool) -> bool;
    /// Load another workflow by id (file name).
    fn load(&self, id: &str) -> Result<Workflow, String>;
}

#[derive(Default, Clone)]
pub struct Engine {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// Where each block step jumps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Jump {
    None,
    /// If: index of its Else (if any) and End.
    If { else_at: Option<usize>, end: usize },
    /// Else: index of the End.
    Else { end: usize },
    /// Repeat: index of the End.
    Repeat { end: usize },
    /// End: index of the If/Repeat it closes.
    End { opener: usize },
}

pub fn match_blocks(steps: &[Step]) -> Result<Vec<Jump>, String> {
    let mut jumps = vec![Jump::None; steps.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        match s {
            Step::If { .. } | Step::Repeat { .. } => open.push(i),
            Step::Else => {
                let Some(&o) = open.last() else {
                    return Err(format!("Step {}: Else without an If", i + 1));
                };
                match (&steps[o], jumps[o]) {
                    (Step::If { .. }, Jump::None) => jumps[o] = Jump::If { else_at: Some(i), end: 0 },
                    (Step::If { .. }, _) => return Err(format!("Step {}: second Else in one If", i + 1)),
                    _ => return Err(format!("Step {}: Else inside a Repeat; add an End first", i + 1)),
                }
            }
            Step::End => {
                let Some(o) = open.pop() else {
                    return Err(format!("Step {}: End without an If or Repeat", i + 1));
                };
                jumps[i] = Jump::End { opener: o };
                match steps[o] {
                    Step::If { .. } => {
                        let else_at = match jumps[o] {
                            Jump::If { else_at, .. } => else_at,
                            _ => None,
                        };
                        jumps[o] = Jump::If { else_at, end: i };
                        if let Some(e) = else_at {
                            jumps[e] = Jump::Else { end: i };
                        }
                    }
                    _ => jumps[o] = Jump::Repeat { end: i },
                }
            }
            _ => {}
        }
    }
    if let Some(o) = open.pop() {
        return Err(format!("Step {}: this block has no End", o + 1));
    }
    Ok(jumps)
}

struct Run<'a> {
    engine: &'a Engine,
    host: &'a dyn Host,
    on_event: &'a dyn Fn(RunEvent),
    vars: HashMap<String, String>,
    held: Vec<String>,
    delay: Duration,
}

impl Engine {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Start a run. Returns an error if one is already running or the
    /// workflow's blocks don't line up.
    pub fn start(
        &self,
        name: String,
        wf: Workflow,
        host: Arc<dyn Host>,
        on_event: impl Fn(RunEvent) + Send + 'static,
    ) -> Result<(), String> {
        match_blocks(&wf.steps)?;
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
            let mut run = Run {
                engine: &me,
                host: host.as_ref(),
                on_event: &on_event,
                vars: HashMap::new(),
                held: Vec::new(),
                delay: Duration::from_millis(wf.delay_ms),
            };
            let result = run.start(&name, &wf);
            // Never leave a key stuck down.
            for k in run.held.drain(..).rev() {
                let _ = platform::key_event(&k, false);
            }
            let stopped = me.cancelled();
            me.running.store(false, Ordering::SeqCst);
            on_event(RunEvent::Finished { name, error: result.err(), stopped });
        });
        Ok(())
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
}

impl Run<'_> {
    fn cancelled(&self) -> bool {
        self.engine.cancelled()
    }

    fn start(&mut self, name: &str, wf: &Workflow) -> Result<(), String> {
        // Hotkey runs start when the key is released; a short grace period
        // lets the user's fingers come off the modifier keys too. Keyflow
        // never reads keyboard state, so it can't see what's being typed.
        self.engine.sleep(Duration::from_millis(250));
        self.steps(name, wf, 0)
    }

    fn steps(&mut self, name: &str, wf: &Workflow, depth: usize) -> Result<(), String> {
        if depth > MAX_NESTING {
            return Err("Workflows call each other too deeply (a loop?)".into());
        }
        let jumps = match_blocks(&wf.steps).map_err(|e| format!("{name}: {e}"))?;
        if let Some(w) = wf.window() {
            let w = self.render(w)?;
            let engine = self.engine;
            platform::focus_window(&w, Duration::from_secs(5), &|| engine.cancelled())?;
        }
        // (repeat step index, current pass, total passes)
        let mut loops: Vec<(usize, u32, u32)> = Vec::new();
        let mut pc = 0;
        while pc < wf.steps.len() {
            if self.cancelled() {
                return Ok(());
            }
            let step = &wf.steps[pc];
            if depth == 0 {
                (self.on_event)(RunEvent::Step { name: name.to_string(), index: pc });
            }
            let at = |e: String| {
                if depth == 0 {
                    format!("Step {}: {e}", pc + 1)
                } else {
                    format!("{name}, step {}: {e}", pc + 1)
                }
            };
            match (step, jumps[pc]) {
                (Step::If { condition }, Jump::If { else_at, end }) => {
                    pc = if self.check(condition).map_err(at)? {
                        pc + 1
                    } else {
                        else_at.unwrap_or(end) + 1
                    };
                }
                // Reaching Else means the If branch ran; skip to the End.
                (Step::Else, Jump::Else { end }) => pc = end + 1,
                (Step::Repeat { times }, Jump::Repeat { end }) => {
                    if *times == 0 {
                        pc = end + 1;
                    } else {
                        loops.push((pc, 1, *times));
                        self.vars.insert("repeat".into(), "1".into());
                        pc += 1;
                    }
                }
                (Step::End, Jump::End { opener }) => {
                    if matches!(wf.steps[opener], Step::Repeat { .. }) {
                        let top = loops.last_mut().expect("loop frame for Repeat");
                        if top.1 < top.2 {
                            top.1 += 1;
                            self.vars.insert("repeat".into(), top.1.to_string());
                            pc = opener + 1;
                            continue;
                        }
                        loops.pop();
                        if let Some(outer) = loops.last() {
                            self.vars.insert("repeat".into(), outer.1.to_string());
                        }
                    }
                    pc += 1;
                }
                (Step::RunWorkflow { workflow }, _) => {
                    let id = self.render(workflow).map_err(at)?;
                    let sub = self.host.load(&id).map_err(at)?;
                    let sub_name = id.trim_end_matches(".json").to_string();
                    let saved = self.delay;
                    self.delay = Duration::from_millis(sub.delay_ms);
                    let r = self.steps(&sub_name, &sub, depth + 1);
                    self.delay = saved;
                    r?;
                    pc += 1;
                }
                _ => {
                    self.exec(step).map_err(at)?;
                    if !matches!(step, Step::Comment { .. } | Step::Legacy { .. }) {
                        self.engine.sleep(self.delay);
                    }
                    pc += 1;
                }
            }
        }
        Ok(())
    }

    /// Replace `{{name}}` with variable values. Built in: `{{clipboard}}`,
    /// `{{date}}` (YYYY-MM-DD), `{{time}}` (HH:MM:SS), `{{repeat}}`.
    fn render(&self, text: &str) -> Result<String, String> {
        render(text, &self.vars, &|name| match name {
            "clipboard" => Some(platform::get_clipboard().unwrap_or_default()),
            "date" => {
                let (y, m, d, ..) = platform::local_datetime();
                Some(format!("{y:04}-{m:02}-{d:02}"))
            }
            "time" => {
                let (.., h, mi, s) = platform::local_datetime();
                Some(format!("{h:02}:{mi:02}:{s:02}"))
            }
            _ => None,
        })
    }

    fn check(&self, c: &Condition) -> Result<bool, String> {
        let result = match c.subject {
            Subject::ActiveWindow => platform::active_window_matches(&self.render(&c.value)?),
            Subject::WindowExists => platform::window_exists(&self.render(&c.value)?),
            Subject::Clipboard | Subject::Variable => {
                let text = if c.subject == Subject::Clipboard {
                    platform::get_clipboard().unwrap_or_default()
                } else {
                    self.vars.get(c.variable.trim()).cloned().unwrap_or_default()
                };
                compare(&text, c.op, &self.render(&c.value)?)?
            }
        };
        Ok(result != c.negate)
    }

    fn exec(&mut self, step: &Step) -> Result<(), String> {
        let engine = self.engine;
        let cancelled = || engine.cancelled();
        match step {
            Step::Run { path, args } => {
                platform::shell_open(self.render(path)?.trim(), self.render(args)?.trim())
            }
            Step::OpenUrl { url } => platform::shell_open(&web_url(&self.render(url)?)?, ""),
            Step::Key { key, ctrl, shift, alt, win, repeat } => {
                for i in 0..(*repeat).max(1) {
                    if cancelled() {
                        break;
                    }
                    if i > 0 {
                        engine.sleep(self.delay.max(Duration::from_millis(10)));
                    }
                    platform::press_key(key, *ctrl, *shift, *alt, *win)?;
                }
                Ok(())
            }
            Step::KeyHold { key, release } => {
                platform::key_event(key, !release)?;
                let k = key.to_lowercase();
                if *release {
                    self.held.retain(|h| h.to_lowercase() != k);
                } else {
                    self.held.push(key.clone());
                }
                Ok(())
            }
            Step::Text { text } => {
                for c in self.render(text)?.chars() {
                    if cancelled() {
                        break;
                    }
                    platform::type_char(c);
                    thread::sleep(Duration::from_millis(2));
                }
                Ok(())
            }
            Step::Wait { seconds } => {
                engine.sleep(Duration::from_secs_f64(seconds.max(0.0)));
                Ok(())
            }
            Step::FocusWindow { window, timeout } => platform::focus_window(
                &self.render(window)?,
                Duration::from_secs_f64(timeout.max(0.0)),
                &cancelled,
            ),
            Step::Click { button, x, y, relative_to } => {
                let (ox, oy) = origin(*relative_to)?;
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
            Step::Drag { from_x, from_y, to_x, to_y, relative_to } => {
                let (ox, oy) = origin(*relative_to)?;
                let (ax, ay, bx, by) = (ox + from_x, oy + from_y, ox + to_x, oy + to_y);
                platform::move_cursor(ax, ay);
                thread::sleep(Duration::from_millis(40));
                platform::mouse_left(true);
                const STEPS: i32 = 20;
                for i in 1..=STEPS {
                    thread::sleep(Duration::from_millis(12));
                    platform::move_cursor(ax + (bx - ax) * i / STEPS, ay + (by - ay) * i / STEPS);
                }
                thread::sleep(Duration::from_millis(40));
                platform::mouse_left(false);
                Ok(())
            }
            Step::SetVariable { name, value } => {
                let v = self.render(value)?;
                self.vars.insert(name.trim().to_string(), v);
                Ok(())
            }
            Step::Ask { name, prompt } => {
                let prompt = self.render(prompt)?;
                let prompt = if prompt.trim().is_empty() { name.clone() } else { prompt };
                match self.host.ask(&prompt, &cancelled) {
                    Some(v) => {
                        self.vars.insert(name.trim().to_string(), v);
                        Ok(())
                    }
                    None => {
                        engine.stop();
                        Ok(())
                    }
                }
            }
            Step::CopySelection { name } => {
                let before = platform::get_clipboard().unwrap_or_default();
                platform::set_clipboard("")?;
                platform::press_key("c", true, false, false, false)?;
                let start = Instant::now();
                let mut text = String::new();
                while start.elapsed() < Duration::from_millis(600) {
                    thread::sleep(Duration::from_millis(30));
                    text = platform::get_clipboard().unwrap_or_default();
                    if !text.is_empty() {
                        break;
                    }
                }
                if text.is_empty() {
                    // Nothing was selected: put the old clipboard back.
                    let _ = platform::set_clipboard(&before);
                }
                self.vars.insert(name.trim().to_string(), text);
                Ok(())
            }
            Step::SetClipboard { text } => platform::set_clipboard(&self.render(text)?),
            Step::Pause { message } => {
                let message = self.render(message)?;
                if !self.host.pause(&message, &cancelled) {
                    engine.stop();
                }
                Ok(())
            }
            Step::Comment { .. } | Step::Legacy { .. } => Ok(()),
            // Block steps are handled by the interpreter loop.
            Step::If { .. } | Step::Else | Step::Repeat { .. } | Step::End | Step::RunWorkflow { .. } => {
                Ok(())
            }
        }
    }
}

/// Only web and mail links may be opened, so a URL step can't launch
/// programs or files. A bare address gets `https://`.
pub fn web_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return Ok(url.to_string());
    }
    let refuse = || Err(format!("Open URL only opens web (http/https) and mailto links, not \"{url}\""));
    if url.is_empty() {
        return Err("No URL given".into());
    }
    if url.contains('\\') {
        return refuse();
    }
    // Some other scheme ("file:", "ms-settings:", "c:/")? A "host:port" is fine.
    if let Some((scheme, rest)) = lower.split_once(':') {
        let looks_like_scheme = scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic());
        if looks_like_scheme && !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return refuse();
        }
    }
    Ok(format!("https://{url}"))
}

fn origin(rel: RelativeTo) -> Result<(i32, i32), String> {
    match rel {
        RelativeTo::Window => platform::active_window_origin().ok_or_else(|| "No active window".into()),
        RelativeTo::Screen => Ok((0, 0)),
    }
}

pub fn render(
    text: &str,
    vars: &HashMap<String, String>,
    builtin: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return Ok(out);
        };
        let name = after[..end].trim();
        let value = vars
            .get(name)
            .cloned()
            .or_else(|| builtin(name))
            .ok_or_else(|| format!("Unknown variable {{{{{name}}}}}"))?;
        out.push_str(&value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

pub fn compare(text: &str, op: Op, value: &str) -> Result<bool, String> {
    let a = text.trim().to_lowercase();
    let b = value.trim().to_lowercase();
    Ok(match op {
        Op::Equals => a == b,
        Op::Contains => a.contains(&b),
        Op::StartsWith => a.starts_with(&b),
        Op::EndsWith => a.ends_with(&b),
        Op::IsEmpty => a.is_empty(),
        Op::Matches => regex::RegexBuilder::new(value)
            .case_insensitive(true)
            .build()
            .map_err(|e| format!("Bad pattern: {e}"))?
            .is_match(text),
    })
}

/// Shared state for an engine host that shows dialogs: the engine thread
/// waits on `answer` while the UI fills it in.
#[derive(Default)]
pub struct Reply {
    pub answer: Mutex<Option<Option<String>>>,
}

impl Reply {
    /// Wait for the UI's answer, giving up if `cancelled` turns true.
    pub fn wait(&self, cancelled: &dyn Fn() -> bool) -> Option<Option<String>> {
        loop {
            if let Some(a) = self.answer.lock().unwrap().take() {
                return Some(a);
            }
            if cancelled() {
                return None;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
    pub fn clear(&self) {
        *self.answer.lock().unwrap() = None;
    }
    pub fn set(&self, a: Option<String>) {
        *self.answer.lock().unwrap() = Some(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::Condition;

    fn cond() -> Step {
        Step::If { condition: Condition::default() }
    }

    #[test]
    fn matches_blocks() {
        let steps = vec![
            Step::Repeat { times: 2 },
            cond(),
            Step::Comment { text: "a".into() },
            Step::Else,
            Step::Comment { text: "b".into() },
            Step::End,
            Step::End,
        ];
        let j = match_blocks(&steps).unwrap();
        assert_eq!(j[0], Jump::Repeat { end: 6 });
        assert_eq!(j[1], Jump::If { else_at: Some(3), end: 5 });
        assert_eq!(j[3], Jump::Else { end: 5 });
        assert_eq!(j[5], Jump::End { opener: 1 });
        assert_eq!(j[6], Jump::End { opener: 0 });
    }

    #[test]
    fn rejects_bad_blocks() {
        assert!(match_blocks(&[Step::End]).is_err());
        assert!(match_blocks(&[cond()]).is_err());
        assert!(match_blocks(&[Step::Else]).is_err());
        assert!(match_blocks(&[cond(), Step::Else, Step::Else, Step::End]).is_err());
        assert!(match_blocks(&[Step::Repeat { times: 1 }, Step::Else, Step::End]).is_err());
    }

    #[test]
    fn renders_templates() {
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "Luke".to_string());
        let b = |n: &str| (n == "date").then(|| "2026-01-01".to_string());
        assert_eq!(render("Hi {{name}}, {{ date }}!", &vars, &b).unwrap(), "Hi Luke, 2026-01-01!");
        assert_eq!(render("no vars {single}", &vars, &b).unwrap(), "no vars {single}");
        assert_eq!(render("open {{", &vars, &b).unwrap(), "open {{");
        assert!(render("{{missing}}", &vars, &b).is_err());
    }

    struct FakeHost;
    impl Host for FakeHost {
        fn ask(&self, prompt: &str, _: &dyn Fn() -> bool) -> Option<String> {
            Some(format!("answer to {prompt}"))
        }
        fn pause(&self, _: &str, _: &dyn Fn() -> bool) -> bool {
            true
        }
        fn load(&self, id: &str) -> Result<Workflow, String> {
            assert_eq!(id, "sub.json");
            Ok(wf(vec![set("fromSub", "{{n}}!")]))
        }
    }

    fn wf(steps: Vec<Step>) -> Workflow {
        let mut w = Workflow::default_v1();
        w.delay_ms = 0;
        w.steps = steps;
        w
    }
    fn set(name: &str, value: &str) -> Step {
        Step::SetVariable { name: name.into(), value: value.into() }
    }
    fn var_is(name: &str, value: &str) -> Condition {
        Condition {
            subject: Subject::Variable,
            variable: name.into(),
            op: Op::Equals,
            value: value.into(),
            negate: false,
        }
    }

    #[test]
    fn interprets_blocks_and_variables() {
        let steps = vec![
            set("n", ""),
            Step::Repeat { times: 3 },
            Step::Repeat { times: 2 },
            set("n", "{{n}}{{repeat}}"),
            Step::End,
            set("n", "{{n}}|"),
            Step::End,
            Step::If { condition: var_is("n", "12|12|12|") },
            set("ok", "yes"),
            Step::Else,
            set("ok", "no"),
            Step::End,
            Step::If { condition: Condition { negate: true, ..var_is("ok", "yes") } },
            set("ok", "negated wrongly"),
            Step::End,
            Step::Ask { name: "who".into(), prompt: "Name?".into() },
            Step::RunWorkflow { workflow: "sub.json".into() },
            Step::Repeat { times: 0 },
            set("ok", "zero repeat ran"),
            Step::End,
        ];
        let engine = Engine::default();
        let mut run = Run {
            engine: &engine,
            host: &FakeHost,
            on_event: &|_| {},
            vars: HashMap::new(),
            held: Vec::new(),
            delay: Duration::ZERO,
        };
        run.steps("test", &wf(steps), 0).unwrap();
        assert_eq!(run.vars["n"], "12|12|12|");
        assert_eq!(run.vars["ok"], "yes");
        assert_eq!(run.vars["who"], "answer to Name?");
        assert_eq!(run.vars["fromSub"], "12|12|12|!");
    }

    #[test]
    fn stops_runaway_recursion() {
        struct Loop;
        impl Host for Loop {
            fn ask(&self, _: &str, _: &dyn Fn() -> bool) -> Option<String> {
                None
            }
            fn pause(&self, _: &str, _: &dyn Fn() -> bool) -> bool {
                true
            }
            fn load(&self, _: &str) -> Result<Workflow, String> {
                Ok(wf(vec![Step::RunWorkflow { workflow: "self.json".into() }]))
            }
        }
        let engine = Engine::default();
        let mut run = Run {
            engine: &engine,
            host: &Loop,
            on_event: &|_| {},
            vars: HashMap::new(),
            held: Vec::new(),
            delay: Duration::ZERO,
        };
        let err = run.steps("x", &wf(vec![Step::RunWorkflow { workflow: "self.json".into() }]), 0);
        assert!(err.unwrap_err().contains("too deeply"));
    }

    #[test]
    fn limits_urls() {
        assert_eq!(web_url("example.com/x").unwrap(), "https://example.com/x");
        assert_eq!(web_url("localhost:3000").unwrap(), "https://localhost:3000");
        assert_eq!(web_url(" HTTP://a.b ").unwrap(), "HTTP://a.b");
        assert_eq!(web_url("mailto:me@x.com").unwrap(), "mailto:me@x.com");
        assert!(web_url("file:///C:/Windows/system32/cmd.exe").is_err());
        assert!(web_url("ms-settings:display").is_err());
        assert!(web_url("C:\\Windows\\notepad.exe").is_err());
        assert!(web_url("").is_err());
    }

    #[test]
    fn compares_text() {
        assert!(compare("  Yes \n", Op::Equals, "yes").unwrap());
        assert!(compare("Invoice 123", Op::Contains, "voice").unwrap());
        assert!(compare("Invoice 123", Op::StartsWith, "inv").unwrap());
        assert!(compare("Invoice 123", Op::EndsWith, "123").unwrap());
        assert!(compare("  ", Op::IsEmpty, "").unwrap());
        assert!(compare("INV-0042", Op::Matches, r"^inv-\d+$").unwrap());
        assert!(compare("x", Op::Matches, "(").is_err());
    }
}
