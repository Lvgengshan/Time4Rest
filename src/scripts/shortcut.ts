/**
 * Keyboard-event → Tauri accelerator mapping shared by the settings recorder.
 *
 * Mapping is based on `KeyboardEvent.code` rather than `event.key`: on macOS
 * Option+letter produces dead-key characters (e.g. `´`, `∂`) while `code` stays
 * stable. The exported formatter is intentionally presentation-only so the UI
 * layer can render keycaps without duplicating accelerator parsing.
 */

export interface ShortcutKeyboardEvent {
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export const DEFAULT_RESET_SHORTCUT = "CommandOrControl+Shift+R";
export const DEFAULT_TOGGLE_HIDE_SHORTCUT = "CommandOrControl+Shift+H";

const CODE_TO_KEY: Record<string, string> = (() => {
  const map: Record<string, string> = {};
  for (let index = 0; index < 26; index += 1) {
    const letter = String.fromCharCode(65 + index);
    map[`Key${letter}`] = letter;
  }
  for (let digit = 0; digit <= 9; digit += 1) {
    map[`Digit${digit}`] = String(digit);
  }
  for (let fn = 1; fn <= 12; fn += 1) {
    map[`F${fn}`] = `F${fn}`;
  }
  Object.assign(map, {
    Space: "Space",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Semicolon: ";",
    Quote: "'",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Minus: "-",
    Equal: "=",
    Backquote: "`",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
  });
  return map;
})();

const MODIFIER_CODES = new Set([
  "ShiftLeft",
  "ShiftRight",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
]);

type ModifierName = "commandOrControl" | "control" | "alt" | "shift";

const MODIFIER_ALIASES: Record<string, ModifierName> = {
  commandorcontrol: "commandOrControl",
  commandorctrl: "commandOrControl",
  cmdorctrl: "commandOrControl",
  cmdorcontrol: "commandOrControl",
  command: "commandOrControl",
  cmd: "commandOrControl",
  super: "commandOrControl",
  control: "control",
  ctrl: "control",
  alt: "alt",
  option: "alt",
  shift: "shift",
};

/** Returns true for standalone modifier keydowns that should keep recording. */
export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code);
}

/**
 * Builds a normalized accelerator from a keyboard event. Returns `null` for
 * unsupported non-modifier keys; modifier-only events also return `null` so
 * the recorder can keep waiting for the main key.
 */
export function acceleratorFromKeyboardEvent(
  event: ShortcutKeyboardEvent,
  isMac: boolean,
): string | null {
  const key = CODE_TO_KEY[event.code];
  if (!key) {
    return null;
  }

  const modifiers: string[] = [];
  if (isMac ? event.metaKey : event.ctrlKey) {
    modifiers.push("CommandOrControl");
  }
  if (isMac && event.ctrlKey) {
    modifiers.push("Control");
  }
  if (event.altKey) {
    modifiers.push("Alt");
  }
  if (event.shiftKey) {
    modifiers.push("Shift");
  }
  return [...modifiers, key].join("+");
}

interface ParsedAccelerator {
  commandOrControl: boolean;
  control: boolean;
  alt: boolean;
  shift: boolean;
  key: string | null;
}

function parseAccelerator(accelerator: string): ParsedAccelerator {
  const parsed: ParsedAccelerator = {
    commandOrControl: false,
    control: false,
    alt: false,
    shift: false,
    key: null,
  };
  for (const raw of accelerator.split("+")) {
    const token = raw.trim();
    if (!token) {
      continue;
    }
    const modifier = MODIFIER_ALIASES[token.toLowerCase()];
    if (modifier) {
      parsed[modifier] = true;
    } else {
      parsed.key = token;
    }
  }
  return parsed;
}

function displayKey(key: string): string {
  const lower = key.toLowerCase();
  const named: Record<string, string> = {
    space: "Space",
    up: "↑",
    arrowup: "↑",
    down: "↓",
    arrowdown: "↓",
    left: "←",
    arrowleft: "←",
    right: "→",
    arrowright: "→",
    comma: ",",
    period: ".",
    slash: "/",
    semicolon: ";",
    quote: "'",
    bracketleft: "[",
    bracketright: "]",
    backslash: "\\",
    minus: "-",
    equal: "=",
    backquote: "`",
    escape: "Esc",
    enter: "Enter",
    tab: "Tab",
  };
  if (named[lower]) {
    return named[lower];
  }
  if (/^key[a-z]$/.test(lower)) {
    return lower.slice(3).toUpperCase();
  }
  if (/^digit[0-9]$/.test(lower)) {
    return lower.slice(5);
  }
  if (key.length === 1) {
    return /[a-z]/.test(key) ? key.toUpperCase() : key;
  }
  return key.toUpperCase();
}

/**
 * Presentation tokens for a stored accelerator. Examples:
 *   formatAccelerator("CommandOrControl+Shift+R", true)  -> ["⌘", "⇧", "R"]
 *   formatAccelerator("CommandOrControl+Shift+R", false) -> ["Ctrl", "Shift", "R"]
 */
export function formatAccelerator(accelerator: string, isMac: boolean): string[] {
  const parsed = parseAccelerator(accelerator);
  const parts: string[] = [];
  if (parsed.commandOrControl) {
    parts.push(isMac ? "⌘" : "Ctrl");
  }
  if (parsed.control) {
    parts.push(isMac ? "⌃" : "Ctrl");
  }
  if (parsed.alt) {
    parts.push(isMac ? "⌥" : "Alt");
  }
  if (parsed.shift) {
    parts.push(isMac ? "⇧" : "Shift");
  }
  if (parsed.key) {
    parts.push(displayKey(parsed.key));
  }
  return parts;
}

/**
 * H5 safety rule: a global shortcut needs one main key plus at least one of
 * CommandOrControl / Control / Alt. Plain keys and Shift-only combinations are
 * rejected before they reach the backend.
 */
export function isSafeAccelerator(accelerator: string): boolean {
  const parsed = parseAccelerator(accelerator);
  const hasStrongModifier =
    parsed.commandOrControl || parsed.control || parsed.alt;
  return hasConfiguredKey(accelerator) && hasStrongModifier;
}

function hasConfiguredKey(accelerator: string): boolean {
  let keys = 0;
  for (const raw of accelerator.split("+")) {
    const token = raw.trim();
    if (token && !MODIFIER_ALIASES[token.toLowerCase()]) {
      keys += 1;
    }
  }
  return keys === 1;
}
