import { invoke } from "@tauri-apps/api/core";
import type { Capture, DialogInfo, Settings, WindowInfo, Workflow, WorkflowSummary } from "./types";

export const api = {
  list: () => invoke<WorkflowSummary[]>("list_workflows"),
  get: (id: string) => invoke<Workflow>("get_workflow", { id }),
  save: (id: string, workflow: Workflow) => invoke<void>("save_workflow", { id, workflow }),
  create: (name: string) => invoke<string>("create_workflow", { name }),
  rename: (id: string, name: string) => invoke<string>("rename_workflow", { id, name }),
  remove: (id: string) => invoke<void>("delete_workflow", { id }),
  runDraft: (name: string, workflow: Workflow) => invoke<void>("run_draft", { name, workflow }),
  run: (id: string) => invoke<void>("run_workflow", { id }),
  getDialog: () => invoke<DialogInfo | null>("get_dialog"),
  answerDialog: (value: string | null) => invoke<void>("answer_dialog", { value }),
  startRecording: () => invoke<void>("start_recording"),
  stopRecording: () => invoke<void>("stop_recording"),
  stop: () => invoke<void>("stop_workflow"),
  isRunning: () => invoke<boolean>("is_running"),
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  hotkeyProblems: () => invoke<string[]>("hotkey_problems"),
  reload: () => invoke<void>("reload"),
  listWindows: () => invoke<WindowInfo[]>("list_windows"),
  keyNames: () => invoke<string[]>("key_names"),
  checkKey: (key: string) => invoke<void>("check_key", { key }),
  capture: (seconds: number) => invoke<Capture>("capture", { seconds }),
  importSw: (paths: string[]) => invoke<string[]>("import_sw", { paths }),
  openFolder: () => invoke<void>("open_workflows_folder"),
};

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
