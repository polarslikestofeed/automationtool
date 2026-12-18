import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errText } from "./api";
import { hotkeyFromEvent } from "./keyboard";
import { DatalistOfWindows, StepEditor } from "./StepEditor";
import type { NewStepType, RunEvent, Settings, Step, Workflow, WorkflowSummary } from "./types";
import { STEP_GROUPS, STEP_LABELS, blockLayout, newStep } from "./types";

type Toast = { text: string; error?: boolean } | null;

export default function App() {
  const [list, setList] = useState<WorkflowSummary[]>([]);
  const [filter, setFilter] = useState("");
  const [currentId, setCurrentId] = useState<string | null>(null);
  const [draft, setDraft] = useState<Workflow | null>(null);
  const [dirty, setDirty] = useState(false);
  const [running, setRunning] = useState<{ name: string; index: number } | null>(null);
  const [toast, setToast] = useState<Toast>(null);
  const [problems, setProblems] = useState<string[]>([]);
  const [keyNames, setKeyNames] = useState<string[]>([]);
  const [windowTitles, setWindowTitles] = useState<string[]>([]);
  const [showSettings, setShowSettings] = useState(false);
  const toastTimer = useRef<number | undefined>(undefined);

  const notify = useCallback((text: string, error = false) => {
    setToast({ text, error });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), error ? 8000 : 3000);
  }, []);
  const fail = useCallback((e: unknown) => notify(errText(e), true), [notify]);

  const refreshList = useCallback(async () => {
    try {
      setList(await api.list());
    } catch (e) {
      fail(e);
    }
  }, [fail]);

  const refreshWindows = useCallback(async () => {
    try {
      const ws = await api.listWindows();
      const titles = new Set<string>();
      ws.forEach((w) => {
        if (w.title) titles.add(w.title);
        if (w.exe) titles.add(w.exe);
      });
      setWindowTitles([...titles]);
    } catch {
      /* not fatal */
    }
  }, []);

  useEffect(() => {
    refreshList();
    refreshWindows();
    api.keyNames().then(setKeyNames).catch(() => {});
    api.hotkeyProblems().then(setProblems).catch(() => {});
    api.isRunning().then((r) => r && setRunning({ name: "", index: -1 }));
    const offs = [
      listen<RunEvent>("run-event", ({ payload }) => {
        if (payload.kind === "started") setRunning({ name: payload.name, index: -1 });
        if (payload.kind === "step") setRunning({ name: payload.name, index: payload.index });
        if (payload.kind === "finished") {
          setRunning(null);
          if (payload.error) notify(`${payload.name}: ${payload.error}`, true);
          else if (payload.stopped) notify(`${payload.name} stopped`);
        }
      }),
      listen<string[]>("hotkey-problems", ({ payload }) => setProblems(payload)),
    ];
    window.addEventListener("focus", refreshWindows);
    return () => {
      offs.forEach((p) => p.then((off) => off()));
      window.removeEventListener("focus", refreshWindows);
    };
  }, [refreshList, refreshWindows, notify]);

  const currentName = currentId ? currentId.replace(/\.json$/, "") : "";

  const confirmDiscard = () => !dirty || window.confirm("Discard unsaved changes?");

  const openWorkflow = async (id: string) => {
    if (id === currentId || !confirmDiscard()) return;
    try {
      const wf = await api.get(id);
      setCurrentId(id);
      setDraft(wf);
      setDirty(false);
      setShowSettings(false);
    } catch (e) {
      fail(e);
    }
  };

  const update = (fn: (w: Workflow) => Workflow) => {
    setDraft((d) => (d ? fn(d) : d));
    setDirty(true);
  };

  const save = useCallback(async () => {
    if (!currentId || !draft) return;
    try {
      await api.save(currentId, draft);
      setDirty(false);
      await refreshList();
      notify("Saved");
    } catch (e) {
      fail(e);
    }
  }, [currentId, draft, refreshList, notify, fail]);

  const runNow = useCallback(async () => {
    if (!draft) return;
    try {
      await api.runDraft(currentName || "Workflow", draft);
    } catch (e) {
      fail(e);
    }
  }, [draft, currentName, fail]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        save();
      }
      if (e.key === "F5") {
        e.preventDefault();
        runNow();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [save, runNow]);

  const createNew = async () => {
    if (!confirmDiscard()) return;
    const name = window.prompt("Name for the new workflow:", "New workflow");
    if (!name) return;
    try {
      const id = await api.create(name);
      await refreshList();
      setDirty(false);
      setCurrentId(id);
      setDraft(await api.get(id));
      setShowSettings(false);
    } catch (e) {
      fail(e);
    }
  };

  const rename = async (name: string) => {
    if (!currentId || !name.trim() || name === currentName) return;
    try {
      if (dirty && draft) await api.save(currentId, draft);
      const id = await api.rename(currentId, name.trim());
      setCurrentId(id);
      setDirty(false);
      await refreshList();
    } catch (e) {
      fail(e);
    }
  };

  const remove = async () => {
    if (!currentId || !window.confirm(`Delete "${currentName}"? This can't be undone.`)) return;
    try {
      await api.remove(currentId);
      setCurrentId(null);
      setDraft(null);
      setDirty(false);
      await refreshList();
    } catch (e) {
      fail(e);
    }
  };

  const importOld = async () => {
    try {
      const picked = await open({
        multiple: true,
        title: "Import old .sw workflows",
        filters: [{ name: "Old .sw workflow", extensions: ["sw"] }],
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      const ids = await api.importSw(paths);
      await refreshList();
      notify(`Imported ${ids.length} workflow${ids.length === 1 ? "" : "s"}`);
    } catch (e) {
      fail(e);
    }
  };

  const setStep = (i: number, s: Step) => update((w) => ({ ...w, steps: w.steps.map((x, j) => (j === i ? s : x)) }));
  const moveStep = (i: number, delta: number) =>
    update((w) => {
      const j = i + delta;
      if (j < 0 || j >= w.steps.length) return w;
      const steps = [...w.steps];
      [steps[i], steps[j]] = [steps[j], steps[i]];
      return { ...w, steps };
    });
  // If and Repeat come with their End, so blocks always line up.
  const addStep = (type: NewStepType) =>
    update((w) => ({
      ...w,
      steps: [...w.steps, newStep(type), ...(type === "if" || type === "repeat" ? [newStep("end")] : [])],
    }));
  const layout = useMemo(() => blockLayout(draft?.steps ?? []), [draft]);

  const shown = useMemo(
    () => list.filter((w) => w.name.toLowerCase().includes(filter.toLowerCase())),
    [list, filter],
  );
  const runningHere = running && running.name === currentName;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">Keyflow</div>
        <input className="search" placeholder="Search workflows" value={filter} onChange={(e) => setFilter(e.target.value)} />
        <div className="wf-list">
          {shown.map((w) => (
            <button
              key={w.id}
              className={`wf ${w.id === currentId ? "selected" : ""} ${w.error ? "broken" : ""}`}
              onClick={() => openWorkflow(w.id)}
              onDoubleClick={() => api.run(w.id).catch(fail)}
              title={w.error ?? "Double-click to run"}
            >
              <span className="wf-name">{w.name}</span>
              {w.hotkey && <span className="wf-hotkey">{w.hotkey}</span>}
            </button>
          ))}
          {list.length === 0 && <p className="hint">No workflows yet. Create one, or import your old .sw files.</p>}
        </div>
        <div className="sidebar-actions">
          <button className="primary" onClick={createNew}>+ New workflow</button>
          <button onClick={importOld}>Import old .sw files</button>
          <div className="row">
            <button className="grow" onClick={() => api.openFolder().catch(fail)}>Folder</button>
            <button className="grow" onClick={() => { api.reload().then(refreshList).catch(fail); }}>Refresh</button>
            <button className="grow" onClick={() => confirmDiscard() && (setShowSettings(true), setCurrentId(null), setDraft(null), setDirty(false))}>
              Settings
            </button>
          </div>
        </div>
      </aside>

      <main className="main">
        {problems.length > 0 && (
          <div className="problems">
            {problems.map((p) => (
              <div key={p}>⚠ {p}</div>
            ))}
          </div>
        )}

        {showSettings ? (
          <SettingsPanel onSaved={() => { notify("Settings saved"); refreshList(); }} onError={fail} />
        ) : draft && currentId ? (
          <>
            <header className="editor-head">
              <input
                key={currentId}
                className="title-input"
                defaultValue={currentName}
                onBlur={(e) => rename(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
              />
              <div className="head-actions">
                {running ? (
                  <button className="danger" onClick={() => api.stop()}>■ Stop</button>
                ) : (
                  <button className="primary" onClick={runNow} title="Run (F5)">▶ Run</button>
                )}
                <button onClick={save} disabled={!dirty} title="Save (Ctrl+S)">{dirty ? "Save" : "Saved"}</button>
                <button className="danger subtle" onClick={remove}>Delete</button>
              </div>
            </header>

            <section className="wf-settings">
              <label>
                Hotkey
                <HotkeyInput value={draft.hotkey ?? ""} onChange={(h) => update((w) => ({ ...w, hotkey: h || null }))} />
              </label>
              <label className="grow">
                Focus this window first
                <input
                  list="window-titles"
                  placeholder="Optional: part of the title, or program.exe"
                  value={draft.window ?? ""}
                  onChange={(e) => update((w) => ({ ...w, window: e.target.value || null }))}
                />
                <DatalistOfWindows titles={windowTitles} />
              </label>
              <label>
                Pause between steps
                <span className="inline">
                  <input
                    type="number"
                    min={0}
                    step={10}
                    className="small"
                    value={draft.delayMs}
                    onChange={(e) => update((w) => ({ ...w, delayMs: Math.max(0, Math.round(Number(e.target.value) || 0)) }))}
                  />
                  ms
                </span>
              </label>
            </section>

            {layout.problem && <div className="problems">⚠ {layout.problem}</div>}
            <p className="hint vars-hint">
              Use <code>{"{{name}}"}</code> in text to insert a variable. Built in: <code>{"{{clipboard}}"}</code>,{" "}
              <code>{"{{date}}"}</code>, <code>{"{{time}}"}</code>, <code>{"{{repeat}}"}</code>.
            </p>
            <section className="steps">
              {draft.steps.map((s, i) => (
                <StepEditor
                  key={i}
                  step={s}
                  index={i}
                  depth={layout.depth[i] ?? 0}
                  workflows={list.filter((w) => w.id !== currentId)}
                  active={!!runningHere && running!.index === i}
                  keyNames={keyNames}
                  windowTitles={windowTitles}
                  onChange={(ns) => setStep(i, ns)}
                  onMove={(d) => moveStep(i, d)}
                  onDuplicate={() => update((w) => ({ ...w, steps: [...w.steps.slice(0, i + 1), structuredClone(s), ...w.steps.slice(i + 1)] }))}
                  onDelete={() => update((w) => ({ ...w, steps: w.steps.filter((_, j) => j !== i) }))}
                  onError={fail}
                />
              ))}
              {draft.steps.length === 0 && <p className="hint">Add the first step below.</p>}
            </section>

            <section className="add-step">
              {STEP_GROUPS.map((g) => (
                <div key={g.label} className="add-group">
                  <span className="add-label">{g.label}</span>
                  {g.types.map((t) => (
                    <button key={t} onClick={() => addStep(t)}>+ {STEP_LABELS[t]}</button>
                  ))}
                </div>
              ))}
            </section>
          </>
        ) : (
          <div className="empty">
            <h2>Pick a workflow, or make a new one</h2>
            <p>Workflows run from their hotkey, from the tray icon, or from the quick menu.</p>
          </div>
        )}
      </main>

      <footer className="status">
        {running ? (
          <span>
            Running <b>{running.name}</b>
            {running.index >= 0 && ` · step ${running.index + 1}`} ·{" "}
            <a href="#" onClick={(e) => { e.preventDefault(); api.stop(); }}>stop</a>
          </span>
        ) : (
          <span>Ready</span>
        )}
        {toast && <span className={`toast ${toast.error ? "error" : ""}`}>{toast.text}</span>}
      </footer>
    </div>
  );
}

export function HotkeyInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [recording, setRecording] = useState(false);
  return (
    <span className="hotkey-input">
      <input
        readOnly
        className={recording ? "recording" : ""}
        value={recording ? "Press keys…" : value || "None"}
        onFocus={() => setRecording(true)}
        onBlur={() => setRecording(false)}
        onKeyDown={(e) => {
          e.preventDefault();
          if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
            (e.target as HTMLInputElement).blur();
            return;
          }
          const h = hotkeyFromEvent(e);
          if (h) {
            onChange(h);
            (e.target as HTMLInputElement).blur();
          }
        }}
      />
      {value && (
        <button title="Clear hotkey" onClick={() => onChange("")}>✕</button>
      )}
    </span>
  );
}

function SettingsPanel({ onSaved, onError }: { onSaved: () => void; onError: (e: unknown) => void }) {
  const [s, setS] = useState<Settings | null>(null);
  useEffect(() => {
    api.getSettings().then(setS).catch(onError);
  }, [onError]);
  if (!s) return null;
  return (
    <div className="settings">
      <h2>Settings</h2>
      <label>
        Workflows folder
        <span className="row">
          <input className="grow" value={s.workflowsDir} onChange={(e) => setS({ ...s, workflowsDir: e.target.value })} />
          <button
            onClick={async () => {
              const dir = await open({ directory: true, defaultPath: s.workflowsDir });
              if (typeof dir === "string") setS({ ...s, workflowsDir: dir });
            }}
          >
            Browse
          </button>
        </span>
      </label>
      <label>
        Stop a running workflow
        <HotkeyInput value={s.stopHotkey} onChange={(v) => setS({ ...s, stopHotkey: v })} />
      </label>
      <label>
        Continue a paused workflow
        <HotkeyInput value={s.continueHotkey} onChange={(v) => setS({ ...s, continueHotkey: v })} />
      </label>
      <label>
        Open the quick menu
        <HotkeyInput value={s.menuHotkey} onChange={(v) => setS({ ...s, menuHotkey: v })} />
      </label>
      <p className="hint">
        Keyflow works fully offline. It never contacts a server; the only network activity is the web pages your own
        "Open URL" steps open in your browser.
      </p>
      <button className="primary" onClick={() => api.setSettings(s).then(onSaved).catch(onError)}>
        Save settings
      </button>
    </div>
  );
}
