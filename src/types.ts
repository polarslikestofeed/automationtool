export type ClickButton = "left" | "right" | "middle" | "double";
export type RelativeTo = "window" | "screen";

export type Step =
  | { type: "run"; path: string; args: string }
  | { type: "openUrl"; url: string }
  | { type: "key"; key: string; ctrl: boolean; shift: boolean; alt: boolean; win: boolean; repeat: number }
  | { type: "text"; text: string }
  | { type: "wait"; seconds: number }
  | { type: "focusWindow"; window: string; timeout: number }
  | { type: "click"; button: ClickButton; x: number; y: number; relativeTo: RelativeTo }
  | { type: "keyHold"; key: string; release: boolean }
  | { type: "drag"; fromX: number; fromY: number; toX: number; toY: number; relativeTo: RelativeTo }
  | { type: "if"; condition: Condition }
  | { type: "else" }
  | { type: "repeat"; times: number }
  | { type: "end" }
  | { type: "setVariable"; name: string; value: string }
  | { type: "ask"; name: string; prompt: string }
  | { type: "copySelection"; name: string }
  | { type: "setClipboard"; text: string }
  | { type: "runWorkflow"; workflow: string }
  | { type: "pause"; message: string }
  | { type: "comment"; text: string }
  | { type: "legacy"; raw: unknown };

export type StepType = Step["type"];
export type NewStepType = Exclude<StepType, "legacy">;

export type Subject = "clipboard" | "variable" | "activeWindow" | "windowExists";
export type Op = "equals" | "contains" | "startsWith" | "endsWith" | "isEmpty" | "matches";
export interface Condition {
  subject: Subject;
  variable: string;
  op: Op;
  value: string;
  negate: boolean;
}

export interface DialogInfo {
  kind: "ask" | "pause";
  text: string;
  workflow: string;
}

export interface Workflow {
  version: number;
  hotkey?: string | null;
  window?: string | null;
  delayMs: number;
  steps: Step[];
}

export interface WorkflowSummary {
  id: string;
  name: string;
  hotkey: string | null;
  error: string | null;
}

export interface Settings {
  workflowsDir: string;
  stopHotkey: string;
  menuHotkey: string;
  continueHotkey: string;
}

export interface WindowInfo {
  title: string;
  exe: string;
}

export interface Capture {
  screenX: number;
  screenY: number;
  windowX: number;
  windowY: number;
  window: WindowInfo | null;
}

export type RunEvent =
  | { kind: "started"; name: string }
  | { kind: "step"; name: string; index: number }
  | { kind: "finished"; name: string; error: string | null; stopped: boolean };

export const STEP_LABELS: Record<NewStepType, string> = {
  key: "Press key",
  keyHold: "Hold/release key",
  text: "Type text",
  click: "Click",
  drag: "Drag",
  wait: "Wait",
  focusWindow: "Focus window",
  run: "Run program",
  openUrl: "Open URL",
  if: "If",
  else: "Else",
  repeat: "Repeat",
  end: "End",
  setVariable: "Set variable",
  ask: "Ask me",
  copySelection: "Copy selection",
  setClipboard: "Set clipboard",
  runWorkflow: "Run workflow",
  pause: "Pause",
  comment: "Comment",
};

/** Groups shown in the "add step" bar. */
export const STEP_GROUPS: { label: string; types: NewStepType[] }[] = [
  { label: "Keyboard & mouse", types: ["key", "text", "click", "drag", "keyHold"] },
  { label: "Apps & windows", types: ["run", "openUrl", "focusWindow"] },
  { label: "Logic", types: ["if", "else", "repeat", "end", "wait", "pause", "runWorkflow"] },
  { label: "Data", types: ["ask", "setVariable", "copySelection", "setClipboard"] },
  { label: "Other", types: ["comment"] },
];

export function newStep(type: NewStepType): Step {
  switch (type) {
    case "run":
      return { type, path: "", args: "" };
    case "openUrl":
      return { type, url: "" };
    case "key":
      return { type, key: "", ctrl: false, shift: false, alt: false, win: false, repeat: 1 };
    case "keyHold":
      return { type, key: "", release: false };
    case "text":
      return { type, text: "" };
    case "wait":
      return { type, seconds: 1 };
    case "focusWindow":
      return { type, window: "", timeout: 5 };
    case "click":
      return { type, button: "left", x: 0, y: 0, relativeTo: "window" };
    case "drag":
      return { type, fromX: 0, fromY: 0, toX: 0, toY: 0, relativeTo: "window" };
    case "if":
      return { type, condition: { subject: "clipboard", variable: "", op: "contains", value: "", negate: false } };
    case "else":
      return { type };
    case "repeat":
      return { type, times: 2 };
    case "end":
      return { type };
    case "setVariable":
      return { type, name: "", value: "" };
    case "ask":
      return { type, name: "", prompt: "" };
    case "copySelection":
      return { type, name: "selection" };
    case "setClipboard":
      return { type, text: "" };
    case "runWorkflow":
      return { type, workflow: "" };
    case "pause":
      return { type, message: "" };
    case "comment":
      return { type, text: "" };
  }
}

/** Indent level of each step, and a problem message for unmatched blocks. */
export function blockLayout(steps: Step[]): { depth: number[]; problem: string | null } {
  const depth: number[] = [];
  const open: { type: StepType; index: number; hasElse: boolean }[] = [];
  let problem: string | null = null;
  steps.forEach((s, i) => {
    if (s.type === "else") {
      const top = open[open.length - 1];
      if (!top || top.type !== "if" || top.hasElse) problem ??= `Step ${i + 1}: Else needs a matching If`;
      else top.hasElse = true;
      depth.push(Math.max(0, open.length - 1));
    } else if (s.type === "end") {
      if (!open.pop()) problem ??= `Step ${i + 1}: End without an If or Repeat`;
      depth.push(open.length);
    } else {
      depth.push(open.length);
      if (s.type === "if" || s.type === "repeat") open.push({ type: s.type, index: i, hasElse: false });
    }
  });
  if (open.length) problem ??= `Step ${open[open.length - 1].index + 1}: this block has no End`;
  return { depth, problem };
}

/**
 * Steps from `start` to the end, made runnable on their own: when starting
 * inside a block, its Else branch is skipped and its End dropped.
 */
export function stepsFrom(steps: Step[], start: number): Step[] {
  const out: Step[] = [];
  let depth = 0;
  for (let i = start; i < steps.length; i++) {
    const s = steps[i];
    if (depth === 0 && s.type === "else") {
      // We were in the If branch: skip the Else branch up to its End.
      let d = 0;
      for (i++; i < steps.length; i++) {
        const t = steps[i].type;
        if (t === "if" || t === "repeat") d++;
        else if (t === "end") {
          if (d === 0) break;
          d--;
        }
      }
      continue;
    }
    if (depth === 0 && s.type === "end") continue;
    if (s.type === "if" || s.type === "repeat") depth++;
    if (s.type === "end") depth--;
    out.push(s);
  }
  return out;
}

export const BLOCK_TYPES: StepType[] = ["if", "else", "repeat", "end"];
