import { useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errText } from "./api";
import type { WorkflowSummary } from "./types";

/** Small always-on-top launcher: type to filter, Enter to run, Esc to close. */
export default function QuickMenu() {
  const [list, setList] = useState<WorkflowSummary[]>([]);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);

  const load = () => {
    setQ("");
    setSel(0);
    setError("");
    api.list().then((l) => setList(l.filter((w) => !w.error))).catch((e) => setError(errText(e)));
    setTimeout(() => input.current?.focus(), 30);
  };

  useEffect(() => {
    load();
    const off = listen("quick-menu-opened", load);
    return () => {
      off.then((f) => f());
    };
  }, []);

  const shown = useMemo(() => {
    const t = q.toLowerCase();
    return list.filter((w) => w.name.toLowerCase().includes(t));
  }, [list, q]);

  const hide = () => getCurrentWindow().hide();
  const run = (w?: WorkflowSummary) => {
    if (!w) return;
    api.run(w.id).catch((e) => setError(errText(e)));
  };

  return (
    <div
      className="quick"
      onKeyDown={(e) => {
        if (e.key === "Escape") hide();
        else if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, shown.length - 1)); }
        else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
        else if (e.key === "Enter") run(shown[sel]);
      }}
    >
      <input
        ref={input}
        className="quick-search"
        placeholder="Run a workflow…"
        value={q}
        onChange={(e) => { setQ(e.target.value); setSel(0); }}
      />
      <div className="quick-list">
        {shown.map((w, i) => (
          <div
            key={w.id}
            className={`quick-item ${i === sel ? "sel" : ""}`}
            onMouseEnter={() => setSel(i)}
            onClick={() => run(w)}
          >
            <span>{w.name}</span>
            {w.hotkey && <span className="wf-hotkey">{w.hotkey}</span>}
          </div>
        ))}
        {shown.length === 0 && <div className="hint">No matching workflows</div>}
      </div>
      {error && <div className="quick-error">{error}</div>}
    </div>
  );
}
