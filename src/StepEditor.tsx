import { useState } from "react";
import { api, errText } from "./api";
import { keyStepFromEvent } from "./keyboard";
import type { Step } from "./types";
import { STEP_LABELS } from "./types";

interface Props {
  step: Step;
  index: number;
  active: boolean;
  keyNames: string[];
  windowTitles: string[];
  onChange: (s: Step) => void;
  onMove: (delta: number) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onError: (msg: string) => void;
}

export function StepEditor(props: Props) {
  const { step, index, active, onChange } = props;
  const label = step.type === "legacy" ? "Old step" : STEP_LABELS[step.type];
  return (
    <div className={`step step-${step.type} ${active ? "active" : ""}`}>
      <div className="step-num">{index + 1}</div>
      <div className="step-kind">{label}</div>
      <div className="step-body">
        <StepFields {...props} step={step} onChange={onChange} />
      </div>
      <div className="step-tools">
        <button title="Move up" onClick={() => props.onMove(-1)}>↑</button>
        <button title="Move down" onClick={() => props.onMove(1)}>↓</button>
        <button title="Duplicate" onClick={props.onDuplicate}>⧉</button>
        <button title="Delete" className="danger" onClick={props.onDelete}>✕</button>
      </div>
    </div>
  );
}

function num(v: string, fallback = 0): number {
  const n = Number(v);
  return Number.isFinite(n) ? n : fallback;
}

function StepFields({ step, onChange, keyNames, windowTitles, onError }: Props) {
  const [capturing, setCapturing] = useState(false);

  switch (step.type) {
    case "run":
      return (
        <div className="row">
          <input
            className="grow"
            placeholder="Program, file or folder, e.g. C:\Windows\notepad.exe"
            value={step.path}
            onChange={(e) => onChange({ ...step, path: e.target.value })}
          />
          <input
            placeholder="Arguments (optional)"
            value={step.args}
            onChange={(e) => onChange({ ...step, args: e.target.value })}
          />
        </div>
      );
    case "openUrl":
      return (
        <input
          className="grow"
          placeholder="example.com/page"
          value={step.url}
          onChange={(e) => onChange({ ...step, url: e.target.value })}
        />
      );
    case "key":
      return (
        <div className="row">
          <input
            className="key-input"
            list="key-names"
            placeholder="Key, or click Record"
            value={step.key}
            onChange={(e) => onChange({ ...step, key: e.target.value })}
            onBlur={() => {
              if (step.key) api.checkKey(step.key).catch((e) => onError(errText(e)));
            }}
          />
          <datalist id="key-names">
            {keyNames.map((k) => (
              <option key={k} value={k} />
            ))}
          </datalist>
          <input
            className="recorder"
            readOnly
            placeholder="Record"
            title="Click here, then press the key combination"
            onKeyDown={(e) => {
              e.preventDefault();
              const k = keyStepFromEvent(e);
              if (k) {
                onChange({ ...step, ...k });
                (e.target as HTMLInputElement).blur();
              }
            }}
          />
          {(["ctrl", "shift", "alt", "win"] as const).map((m) => (
            <label key={m} className="check">
              <input type="checkbox" checked={step[m]} onChange={(e) => onChange({ ...step, [m]: e.target.checked })} />
              {m === "win" ? "Win" : m[0].toUpperCase() + m.slice(1)}
            </label>
          ))}
          <label className="inline">
            ×
            <input
              type="number"
              min={1}
              className="small"
              value={step.repeat}
              onChange={(e) => onChange({ ...step, repeat: Math.max(1, Math.round(num(e.target.value, 1))) })}
            />
          </label>
        </div>
      );
    case "text":
      return (
        <textarea
          rows={Math.min(8, Math.max(2, step.text.split("\n").length))}
          placeholder="Text to type"
          value={step.text}
          onChange={(e) => onChange({ ...step, text: e.target.value })}
        />
      );
    case "wait":
      return (
        <label className="inline">
          <input
            type="number"
            min={0}
            step={0.1}
            className="small"
            value={step.seconds}
            onChange={(e) => onChange({ ...step, seconds: Math.max(0, num(e.target.value)) })}
          />
          seconds
        </label>
      );
    case "focusWindow":
      return (
        <div className="row">
          <input
            className="grow"
            list="window-titles"
            placeholder="Part of the window title, or program.exe"
            value={step.window}
            onChange={(e) => onChange({ ...step, window: e.target.value })}
          />
          <label className="inline">
            wait up to
            <input
              type="number"
              min={0}
              step={0.5}
              className="small"
              value={step.timeout}
              onChange={(e) => onChange({ ...step, timeout: Math.max(0, num(e.target.value)) })}
            />
            s
          </label>
          <DatalistOfWindows titles={windowTitles} />
        </div>
      );
    case "click":
      return (
        <div className="row">
          <select value={step.button} onChange={(e) => onChange({ ...step, button: e.target.value as typeof step.button })}>
            <option value="left">Left click</option>
            <option value="double">Double click</option>
            <option value="right">Right click</option>
            <option value="middle">Middle click</option>
          </select>
          <label className="inline">
            x
            <input type="number" className="small" value={step.x} onChange={(e) => onChange({ ...step, x: Math.round(num(e.target.value)) })} />
          </label>
          <label className="inline">
            y
            <input type="number" className="small" value={step.y} onChange={(e) => onChange({ ...step, y: Math.round(num(e.target.value)) })} />
          </label>
          <select
            value={step.relativeTo}
            onChange={(e) => onChange({ ...step, relativeTo: e.target.value as typeof step.relativeTo })}
          >
            <option value="window">in active window</option>
            <option value="screen">on screen</option>
          </select>
          <button
            disabled={capturing}
            title="Keyflow hides for 3 seconds: click into the target window and hold the mouse over the spot"
            onClick={async () => {
              setCapturing(true);
              try {
                const c = await api.capture(3);
                onChange(
                  step.relativeTo === "window"
                    ? { ...step, x: c.windowX, y: c.windowY }
                    : { ...step, x: c.screenX, y: c.screenY },
                );
              } catch (e) {
                onError(errText(e));
              } finally {
                setCapturing(false);
              }
            }}
          >
            {capturing ? "Point at it…" : "Pick (3s)"}
          </button>
        </div>
      );
    case "comment":
      return (
        <input
          className="grow comment-input"
          placeholder="Note to self"
          value={step.text}
          onChange={(e) => onChange({ ...step, text: e.target.value })}
        />
      );
    case "legacy":
      return (
        <div className="legacy">
          Imported from an old .sw file. Not supported yet, so it is skipped when the workflow runs.
          <code>{JSON.stringify(step.raw)}</code>
        </div>
      );
  }
}

export function DatalistOfWindows({ titles }: { titles: string[] }) {
  return (
    <datalist id="window-titles">
      {titles.map((t) => (
        <option key={t} value={t} />
      ))}
    </datalist>
  );
}
