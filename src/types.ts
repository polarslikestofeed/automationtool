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
  | { type: "comment"; text: string }
  | { type: "legacy"; raw: unknown };

export type StepType = Step["type"];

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

export const STEP_LABELS: Record<Exclude<StepType, "legacy">, string> = {
  key: "Press key",
  text: "Type text",
  click: "Click",
  wait: "Wait",
  focusWindow: "Focus window",
  run: "Run program",
  openUrl: "Open URL",
  comment: "Comment",
};

export function newStep(type: Exclude<StepType, "legacy">): Step {
  switch (type) {
    case "run":
      return { type, path: "", args: "" };
    case "openUrl":
      return { type, url: "" };
    case "key":
      return { type, key: "", ctrl: false, shift: false, alt: false, win: false, repeat: 1 };
    case "text":
      return { type, text: "" };
    case "wait":
      return { type, seconds: 1 };
    case "focusWindow":
      return { type, window: "", timeout: 5 };
    case "click":
      return { type, button: "left", x: 0, y: 0, relativeTo: "window" };
    case "comment":
      return { type, text: "" };
  }
}
