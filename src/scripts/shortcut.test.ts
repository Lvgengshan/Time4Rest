import test from "node:test";
import assert from "node:assert/strict";

import {
  DEFAULT_RESET_SHORTCUT,
  DEFAULT_TOGGLE_HIDE_SHORTCUT,
  acceleratorFromKeyboardEvent,
  formatAccelerator,
  isModifierCode,
  isSafeAccelerator,
} from "./shortcut.ts";

function event(
  code: string,
  modifiers: Partial<{
    metaKey: boolean;
    ctrlKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
  }> = {},
) {
  return {
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...modifiers,
  };
}

test("maps letters, digits, function keys, space, punctuation and arrows", () => {
  for (let index = 0; index < 26; index += 1) {
    const letter = String.fromCharCode(65 + index);
    assert.equal(
      acceleratorFromKeyboardEvent(event(`Key${letter}`), false),
      letter,
    );
  }
  for (let digit = 0; digit <= 9; digit += 1) {
    assert.equal(
      acceleratorFromKeyboardEvent(event(`Digit${digit}`), false),
      String(digit),
    );
  }
  for (let fn = 1; fn <= 12; fn += 1) {
    assert.equal(
      acceleratorFromKeyboardEvent(event(`F${fn}`), false),
      `F${fn}`,
    );
  }
  assert.equal(acceleratorFromKeyboardEvent(event("Space"), false), "Space");
  assert.equal(acceleratorFromKeyboardEvent(event("Comma"), false), ",");
  assert.equal(acceleratorFromKeyboardEvent(event("Period"), false), ".");
  assert.equal(acceleratorFromKeyboardEvent(event("Slash"), false), "/");
  assert.equal(acceleratorFromKeyboardEvent(event("Semicolon"), false), ";");
  assert.equal(acceleratorFromKeyboardEvent(event("Quote"), false), "'");
  assert.equal(acceleratorFromKeyboardEvent(event("BracketLeft"), false), "[");
  assert.equal(acceleratorFromKeyboardEvent(event("BracketRight"), false), "]");
  assert.equal(acceleratorFromKeyboardEvent(event("Backslash"), false), "\\");
  assert.equal(acceleratorFromKeyboardEvent(event("Minus"), false), "-");
  assert.equal(acceleratorFromKeyboardEvent(event("Equal"), false), "=");
  assert.equal(acceleratorFromKeyboardEvent(event("Backquote"), false), "`");
  assert.equal(acceleratorFromKeyboardEvent(event("ArrowUp"), false), "Up");
  assert.equal(acceleratorFromKeyboardEvent(event("ArrowDown"), false), "Down");
  assert.equal(acceleratorFromKeyboardEvent(event("ArrowLeft"), false), "Left");
  assert.equal(acceleratorFromKeyboardEvent(event("ArrowRight"), false), "Right");
});

test("uses KeyboardEvent.code so macOS Option dead keys still map", () => {
  assert.equal(
    acceleratorFromKeyboardEvent(
      { ...event("KeyE"), altKey: true, metaKey: true },
      true,
    ),
    "CommandOrControl+Alt+E",
  );
});

test("normalizes modifier order and distinguishes mac Command/Control", () => {
  assert.equal(
    acceleratorFromKeyboardEvent(
      { ...event("KeyK"), altKey: true, ctrlKey: true, metaKey: true, shiftKey: true },
      true,
    ),
    "CommandOrControl+Control+Alt+Shift+K",
  );
  assert.equal(
    acceleratorFromKeyboardEvent(
      { ...event("KeyK"), altKey: true, ctrlKey: true, shiftKey: true },
      false,
    ),
    "CommandOrControl+Alt+Shift+K",
  );
  assert.equal(
    acceleratorFromKeyboardEvent(
      { ...event("KeyK"), ctrlKey: true },
      true,
    ),
    "Control+K",
  );
  assert.equal(
    acceleratorFromKeyboardEvent(
      { ...event("KeyK"), altKey: true },
      false,
    ),
    "Alt+K",
  );
});

test("returns null for unsupported and modifier-only key codes", () => {
  assert.equal(isModifierCode("ShiftLeft"), true);
  assert.equal(isModifierCode("MetaRight"), true);
  assert.equal(isModifierCode("KeyR"), false);
  assert.equal(acceleratorFromKeyboardEvent(event("IntlBackslash"), false), null);
  assert.equal(acceleratorFromKeyboardEvent(event("ShiftLeft"), false), null);
  assert.equal(acceleratorFromKeyboardEvent(event("ControlRight"), false), null);
  assert.equal(acceleratorFromKeyboardEvent(event("AltLeft"), false), null);
  assert.equal(acceleratorFromKeyboardEvent(event("MetaRight"), false), null);
  assert.equal(acceleratorFromKeyboardEvent(event("F13"), false), null);
});

test("formatAccelerator returns mac and Windows keycap tokens", () => {
  assert.deepEqual(formatAccelerator(DEFAULT_RESET_SHORTCUT, true), [
    "⌘",
    "⇧",
    "R",
  ]);
  assert.deepEqual(formatAccelerator(DEFAULT_RESET_SHORTCUT, false), [
    "Ctrl",
    "Shift",
    "R",
  ]);
  assert.deepEqual(formatAccelerator("Control+Alt+ArrowUp", true), [
    "⌃",
    "⌥",
    "↑",
  ]);
  assert.deepEqual(formatAccelerator("Alt+Shift+Comma", false), [
    "Alt",
    "Shift",
    ",",
  ]);
  assert.deepEqual(formatAccelerator(DEFAULT_TOGGLE_HIDE_SHORTCUT, true), [
    "⌘",
    "⇧",
    "H",
  ]);
});

test("isSafeAccelerator rejects plain and Shift-only combinations", () => {
  assert.equal(isSafeAccelerator(DEFAULT_RESET_SHORTCUT), true);
  assert.equal(isSafeAccelerator("Control+Alt+R"), true);
  assert.equal(isSafeAccelerator("Alt+Space"), true);
  assert.equal(isSafeAccelerator("R"), false);
  assert.equal(isSafeAccelerator("Space"), false);
  assert.equal(isSafeAccelerator("Shift+R"), false);
  assert.equal(isSafeAccelerator("Shift+ArrowUp"), false);
  assert.equal(isSafeAccelerator("Shift"), false);
  assert.equal(isSafeAccelerator("CommandOrControl+Shift+"), false);
});
