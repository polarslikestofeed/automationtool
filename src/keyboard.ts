// Turning browser keyboard events into Keyflow key names and hotkey strings.

const MODIFIER_CODES = new Set([
  "ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight",
]);

export function isModifierOnly(e: KeyboardEvent | React.KeyboardEvent): boolean {
  return MODIFIER_CODES.has(e.code);
}

/** Global hotkey string in the format the hotkey parser expects, e.g. "Ctrl+Alt+K". */
export function hotkeyFromEvent(e: KeyboardEvent | React.KeyboardEvent): string | null {
  if (isModifierOnly(e)) return null;
  let key = e.code;
  if (key.startsWith("Key")) key = key.slice(3);
  else if (key.startsWith("Digit")) key = key.slice(5);
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");
  if (e.metaKey) parts.push("Super");
  parts.push(key);
  return parts.join("+");
}

const NAMED: Record<string, string> = {
  " ": "Space",
  Escape: "Esc",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  PageUp: "PgUp",
  PageDown: "PgDn",
  ContextMenu: "AppsKey",
};

/** Key name for a "press key" step, plus the modifiers held. */
export function keyStepFromEvent(e: KeyboardEvent | React.KeyboardEvent) {
  if (isModifierOnly(e)) return null;
  let key: string;
  if (e.code.startsWith("Key")) key = e.code.slice(3).toLowerCase();
  else if (e.code.startsWith("Digit")) key = e.code.slice(5);
  else if (e.code.startsWith("Numpad") && /\d$/.test(e.code)) key = e.code;
  else key = NAMED[e.key] ?? (e.key.length === 1 ? e.key.toLowerCase() : e.key);
  return { key, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, win: e.metaKey };
}
