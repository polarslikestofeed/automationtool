import { useState } from "react";
import { api, errText } from "./api";
import { keyStepFromEvent } from "./keyboard";
import type { Capture, Condition, Op, Step, Subject, WorkflowSummary } from "./types";
import { STEP_LABELS } from "./types";

interface Props {
  step: Step;
  index: number;
  depth: number;
  active: boolean;
  workflows: WorkflowSummary[];
  keyNames: string[];
  windowTitles: string[];
  onChange: (s: Step) => void;
  onMove: (delta: number) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onRunStep: (() => void) | null;
  onRunFrom: () => void;
  dragOver: boolean;
  onDragStart: () => void;
  onDragOver: () => void;
  onDrop: () => void;
  onDragEnd: () => void;
  onError: (msg: string) => void;
}

export function StepEditor(props: Props) {
  const { step, index, depth, active, onChange } = props;
  const label = step.type === "legacy" ? "Old step" : STEP_LABELS[step.type];
  return (
    <div
      className={`step step-${step.type} ${active ? "active" : ""} ${props.dragOver ? "drag-over" : ""}`}
      style={{ marginLeft: depth * 28 }}
      onDragOver={(e) => {
        e.preventDefault();
        props.onDragOver();
      }}
      onDrop={(e) => {
        e.preventDefault();
        props.onDrop();
      }}
    >
      <div
        className="step-num"
        draggable
        title="Drag to move"
        onDragStart={(e) => {
          e.dataTransfer.effectAllowed = "move";
          const row = (e.target as HTMLElement).closest(".step");
          if (row) e.dataTransfer.setDragImage(row, 20, 20);
          props.onDragStart();
        }}
        onDragEnd={props.onDragEnd}
      >
        <span className="grip">⋮⋮</span>
        {index + 1}
      </div>
      <div className="step-kind">{label}</div>
      <div className="step-body">
        <StepFields {...props} step={step} onChange={onChange} />
      </div>
      <div className="step-tools">
        {props.onRunStep && <button title="Run just this step" onClick={props.onRunStep}>▶</button>}
        <button title="Run from this step to the end" onClick={props.onRunFrom}>⏵⏵</button>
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

function StepFields(props: Props) {
  const { step, onChange, keyNames, windowTitles, onError } = props;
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
          <PickButton
            onError={onError}
            onPick={(c) => onChange(step.relativeTo === "window" ? { ...step, x: c.windowX, y: c.windowY } : { ...step, x: c.screenX, y: c.screenY })}
          />
        </div>
      );
    case "keyHold":
      return (
        <div className="row">
          <select value={step.release ? "up" : "down"} onChange={(e) => onChange({ ...step, release: e.target.value === "up" })}>
            <option value="down">Hold down</option>
            <option value="up">Release</option>
          </select>
          <input
            className="key-input"
            list="key-names"
            placeholder="Key, e.g. Shift"
            value={step.key}
            onChange={(e) => onChange({ ...step, key: e.target.value })}
            onBlur={() => {
              if (step.key) api.checkKey(step.key).catch((e) => onError(errText(e)));
            }}
          />
          <span className="hint">Keys still held when the workflow ends are released automatically.</span>
        </div>
      );
    case "drag":
      return (
        <div className="row">
          from
          <input type="number" className="small" value={step.fromX} onChange={(e) => onChange({ ...step, fromX: Math.round(num(e.target.value)) })} />
          <input type="number" className="small" value={step.fromY} onChange={(e) => onChange({ ...step, fromY: Math.round(num(e.target.value)) })} />
          <PickButton
            onError={onError}
            onPick={(c) => onChange(step.relativeTo === "window" ? { ...step, fromX: c.windowX, fromY: c.windowY } : { ...step, fromX: c.screenX, fromY: c.screenY })}
          />
          to
          <input type="number" className="small" value={step.toX} onChange={(e) => onChange({ ...step, toX: Math.round(num(e.target.value)) })} />
          <input type="number" className="small" value={step.toY} onChange={(e) => onChange({ ...step, toY: Math.round(num(e.target.value)) })} />
          <PickButton
            onError={onError}
            onPick={(c) => onChange(step.relativeTo === "window" ? { ...step, toX: c.windowX, toY: c.windowY } : { ...step, toX: c.screenX, toY: c.screenY })}
          />
          <select value={step.relativeTo} onChange={(e) => onChange({ ...step, relativeTo: e.target.value as typeof step.relativeTo })}>
            <option value="window">in active window</option>
            <option value="screen">on screen</option>
          </select>
        </div>
      );
    case "if":
      return <ConditionFields c={step.condition} onChange={(condition) => onChange({ ...step, condition })} />;
    case "else":
      return <span className="hint">Runs when the If above is false</span>;
    case "end":
      return <span className="hint">Ends the block</span>;
    case "repeat":
      return (
        <label className="inline">
          <input
            type="number"
            min={0}
            className="small"
            value={step.times}
            onChange={(e) => onChange({ ...step, times: Math.max(0, Math.round(num(e.target.value, 1))) })}
          />
          times <span className="hint">· the pass number is {"{{repeat}}"}</span>
        </label>
      );
    case "setVariable":
      return (
        <div className="row">
          <VarName value={step.name} onChange={(name) => onChange({ ...step, name })} />
          =
          <input
            className="grow"
            placeholder="Value; can use {{other}} variables"
            value={step.value}
            onChange={(e) => onChange({ ...step, value: e.target.value })}
          />
        </div>
      );
    case "ask":
      return (
        <div className="row">
          <input
            className="grow"
            placeholder="Question to ask, e.g. Invoice number?"
            value={step.prompt}
            onChange={(e) => onChange({ ...step, prompt: e.target.value })}
          />
          into
          <VarName value={step.name} onChange={(name) => onChange({ ...step, name })} />
        </div>
      );
    case "copySelection":
      return (
        <div className="row">
          <span className="hint">Ctrl+C the selected text into</span>
          <VarName value={step.name} onChange={(name) => onChange({ ...step, name })} />
        </div>
      );
    case "setClipboard":
      return (
        <input
          className="grow"
          placeholder="Text; can use {{variables}}"
          value={step.text}
          onChange={(e) => onChange({ ...step, text: e.target.value })}
        />
      );
    case "runWorkflow":
      return (
        <select className="grow" value={step.workflow} onChange={(e) => onChange({ ...step, workflow: e.target.value })}>
          <option value="">Choose a workflow…</option>
          {props.workflows.map((w) => (
            <option key={w.id} value={w.id}>{w.name}</option>
          ))}
          {step.workflow && !props.workflows.some((w) => w.id === step.workflow) && (
            <option value={step.workflow}>{step.workflow} (missing)</option>
          )}
        </select>
      );
    case "pause":
      return (
        <input
          className="grow"
          placeholder="Message to show while paused, e.g. Fill in the form, then continue"
          value={step.message}
          onChange={(e) => onChange({ ...step, message: e.target.value })}
        />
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

function PickButton({ onPick, onError }: { onPick: (c: Capture) => void; onError: (msg: string) => void }) {
  const [busy, setBusy] = useState(false);
  return (
    <button
      disabled={busy}
      title="Keyflow hides for 3 seconds: click into the target window and hold the mouse over the spot"
      onClick={async () => {
        setBusy(true);
        try {
          onPick(await api.capture(3));
        } catch (e) {
          onError(errText(e));
        } finally {
          setBusy(false);
        }
      }}
    >
      {busy ? "Point…" : "Pick"}
    </button>
  );
}

function VarName({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <input
      className="var-name"
      placeholder="variable"
      value={value}
      onChange={(e) => onChange(e.target.value.replace(/[{}\s]/g, ""))}
    />
  );
}

const OPS: [Op, string][] = [
  ["equals", "is"],
  ["contains", "contains"],
  ["startsWith", "starts with"],
  ["endsWith", "ends with"],
  ["isEmpty", "is empty"],
  ["matches", "matches pattern"],
];

function ConditionFields({ c, onChange }: { c: Condition; onChange: (c: Condition) => void }) {
  const textSubject = c.subject === "clipboard" || c.subject === "variable";
  return (
    <div className="row">
      <select value={c.negate ? "not" : "yes"} onChange={(e) => onChange({ ...c, negate: e.target.value === "not" })}>
        <option value="yes">if</option>
        <option value="not">if NOT</option>
      </select>
      <select value={c.subject} onChange={(e) => onChange({ ...c, subject: e.target.value as Subject })}>
        <option value="clipboard">the clipboard</option>
        <option value="variable">variable</option>
        <option value="activeWindow">the active window is</option>
        <option value="windowExists">a window is open:</option>
      </select>
      {c.subject === "variable" && <VarName value={c.variable} onChange={(variable) => onChange({ ...c, variable })} />}
      {textSubject && (
        <select value={c.op} onChange={(e) => onChange({ ...c, op: e.target.value as Op })}>
          {OPS.map(([v, l]) => (
            <option key={v} value={v}>{l}</option>
          ))}
        </select>
      )}
      {!(textSubject && c.op === "isEmpty") && (
        <input
          className="grow"
          list={textSubject ? undefined : "window-titles"}
          placeholder={textSubject ? "text; can use {{variables}}" : "part of the title, or program.exe"}
          value={c.value}
          onChange={(e) => onChange({ ...c, value: e.target.value })}
        />
      )}
    </div>
  );
}
