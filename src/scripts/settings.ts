import {
  api,
  onConfigChanged,
  onTick,
  type AppConfig,
  type Edge,
  type OvertimeEffect,
  type TimerSnapshot,
} from "./ipc";
import {
  DEFAULT_RESET_SHORTCUT,
  DEFAULT_TOGGLE_HIDE_SHORTCUT,
  acceleratorFromKeyboardEvent,
  formatAccelerator,
  isModifierCode,
  isSafeAccelerator,
} from "./shortcut";

type ShortcutKey = "reset_shortcut" | "toggle_hide_shortcut";

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`Missing settings element #${id}`);
  }
  return element as T;
}

const cycleRange = byId<HTMLInputElement>("cycle");
const cycleValue = byId<HTMLOutputElement>("cycle-value");
const thicknessRange = byId<HTMLInputElement>("thickness");
const thicknessValue = byId<HTMLOutputElement>("thickness-value");
const opacityRange = byId<HTMLInputElement>("opacity");
const opacityValue = byId<HTMLOutputElement>("opacity-value");
const resetShortcutInput = byId<HTMLInputElement>("reset-shortcut");
const toggleShortcutInput = byId<HTMLInputElement>("toggle-shortcut");
const shortcutHint = byId<HTMLParagraphElement>("shortcut-hint");
const shortcutRecordHint = byId<HTMLParagraphElement>("shortcut-record-hint");
const shortcutLive = byId<HTMLParagraphElement>("shortcut-live");
const defaultShortcutsButton = byId<HTMLButtonElement>("shortcut-defaults");
const autostartCheckbox = byId<HTMLInputElement>("autostart");
const todayCount = byId<HTMLElement>("today-count");
const saveStatus = byId<HTMLElement>("save-status");
const closeButton = byId<HTMLButtonElement>("close-settings");

const edgeButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>(".edge-option"),
);
const effectButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>(".effect-option"),
);
const presetButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>(".preset"),
);
const recordButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>(".shortcut-record"),
);

const shortcutInputs: Record<ShortcutKey, HTMLInputElement> = {
  reset_shortcut: resetShortcutInput,
  toggle_hide_shortcut: toggleShortcutInput,
};

const isMac = /mac/i.test(navigator.platform || navigator.userAgent);

const FALLBACK_CONFIG: AppConfig = {
  cycle_minutes: 45,
  edge: "top",
  thickness_px: 4,
  opacity: 0.85,
  overtime_effect: "glow",
  launch_at_login: false,
  reset_shortcut: DEFAULT_RESET_SHORTCUT,
  toggle_hide_shortcut: DEFAULT_TOGGLE_HIDE_SHORTCUT,
  sleep_reset_threshold_sec: 300,
};

let config: AppConfig = { ...FALLBACK_CONFIG };
let revision = 0;
let saveTimer: number | undefined;
let saving = false;
let dirty = false;

let recordingKey: ShortcutKey | null = null;
let recordingButton: HTMLButtonElement | null = null;
let recordingPending = false;

function setStatus(message: string): void {
  saveStatus.textContent = message;
}

function setRecordHint(message: string | null): void {
  shortcutRecordHint.hidden = message === null;
  shortcutRecordHint.textContent = message ?? "";
}

function markPreset(): void {
  for (const button of presetButtons) {
    const minutes = Number.parseInt(button.dataset.minutes ?? "", 10);
    button.classList.toggle("is-active", minutes === config.cycle_minutes);
  }
}

function keycapsFor(input: HTMLInputElement): HTMLElement | null {
  return input.parentElement?.querySelector<HTMLElement>(".keycaps") ?? null;
}

function fillKeycaps(
  container: HTMLElement,
  keys: string[],
  options: { ghost?: boolean; prompt?: string } = {},
): void {
  const nodes: Node[] = keys.map((key) => {
    const cap = document.createElement("kbd");
    cap.textContent = key;
    if (key.length > 1 || /[⌘⌃⌥⇧↑↓←→]/.test(key)) {
      cap.classList.add("is-wide");
    }
    return cap;
  });
  if (options.ghost) {
    const ghost = document.createElement("kbd");
    ghost.className = "is-ghost";
    ghost.textContent = "…";
    nodes.push(ghost);
  }
  if (options.prompt) {
    const text = document.createElement("span");
    text.className = "keycaps__prompt";
    text.textContent = options.prompt;
    nodes.push(text);
  }
  container.replaceChildren(...nodes);
}

function renderShortcutInput(
  input: HTMLInputElement,
  accelerator: string,
): void {
  input.value = accelerator;
  const keys = formatAccelerator(accelerator, isMac);
  input.title = keys.join(" + ");
  input.setAttribute("aria-label", keys.join(" "));
  const caps = keycapsFor(input);
  if (caps) {
    fillKeycaps(caps, keys);
  }
}

const RECORD_PROMPT = "按下组合键 · Esc 取消";

/** Live preview of the modifiers currently held while recording. */
function renderLiveModifiers(event: {
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}): void {
  if (!recordingKey) {
    return;
  }
  const caps = keycapsFor(shortcutInputs[recordingKey]);
  if (!caps) {
    return;
  }
  const parts: string[] = [];
  if (isMac ? event.metaKey : event.ctrlKey) {
    parts.push("CommandOrControl");
  }
  if (isMac && event.ctrlKey) {
    parts.push("Control");
  }
  if (event.altKey) {
    parts.push("Alt");
  }
  if (event.shiftKey) {
    parts.push("Shift");
  }
  const keys = formatAccelerator(parts.join("+"), isMac);
  if (keys.length === 0) {
    fillKeycaps(caps, [], { prompt: RECORD_PROMPT });
  } else {
    fillKeycaps(caps, keys, { ghost: true });
  }
}

function renderConfig(): void {
  cycleRange.value = String(config.cycle_minutes);
  cycleValue.value = `${config.cycle_minutes} 分钟`;
  thicknessRange.value = String(config.thickness_px);
  thicknessValue.value = `${config.thickness_px} px`;
  opacityRange.value = config.opacity.toFixed(2);
  opacityValue.value = `${Math.round(config.opacity * 100)}%`;

  for (const button of edgeButtons) {
    const active = button.dataset.edge === config.edge;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", String(active));
  }
  for (const button of effectButtons) {
    const active = button.dataset.effect === config.overtime_effect;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", String(active));
  }
  markPreset();

  renderShortcutInput(resetShortcutInput, config.reset_shortcut);
  renderShortcutInput(toggleShortcutInput, config.toggle_hide_shortcut);
  autostartCheckbox.checked = config.launch_at_login;
}

function renderCount(snapshot: TimerSnapshot): void {
  const count = String(snapshot.today_rest_count);
  if (todayCount.textContent !== count) {
    todayCount.textContent = count;
  }
}

function touch(delay = 140): void {
  revision += 1;
  if (saveTimer !== undefined) {
    window.clearTimeout(saveTimer);
  }
  saveTimer = window.setTimeout(() => {
    saveTimer = undefined;
    void save();
  }, delay);
}

async function save(): Promise<void> {
  if (saving) {
    dirty = true;
    return;
  }
  saving = true;
  const requestRevision = revision;
  const request = { ...config };
  setStatus("保存中…");

  try {
    const saved = await api.updateConfig(request);
    if (requestRevision === revision) {
      config = saved;
      renderConfig();
    }
    setStatus("已保存");
    await refreshShortcutStatus();
  } catch (error) {
    console.error("Time4Rest settings failed to save", error);
    setStatus("保存失败");
  } finally {
    saving = false;
    if (dirty) {
      dirty = false;
      void save();
    }
  }
}

async function refreshShortcutStatus(): Promise<void> {
  try {
    const status = await api.getShortcutStatus();
    const messages: string[] = [];
    if (status.reset_error) {
      messages.push(
        "“立即休息”快捷键未生效，请检查格式或是否已被占用。",
      );
    }
    if (status.toggle_error) {
      messages.push(
        "“显示 / 隐藏”快捷键未生效，请检查格式或是否已被占用。",
      );
    }
    shortcutHint.hidden = messages.length === 0;
    shortcutHint.textContent = messages.join(" ");
  } catch {
    // A transient IPC failure should not distract the user.
  }
}

function setEdge(edge: Edge): void {
  config.edge = edge;
  for (const button of edgeButtons) {
    const active = button.dataset.edge === edge;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", String(active));
  }
  touch(0);
}

function setOvertimeEffect(effect: OvertimeEffect): void {
  config.overtime_effect = effect;
  for (const button of effectButtons) {
    const active = button.dataset.effect === effect;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", String(active));
  }
  touch(0);
}

function setRecordingUi(active: boolean): void {
  for (const button of recordButtons) {
    const isActive = active && button === recordingButton;
    button.classList.toggle("is-recording", isActive);
    button.setAttribute("aria-pressed", String(isActive));
    button.textContent = isActive ? "录制中…" : "录制";
    button.disabled = active && !isActive;
  }
  for (const [key, input] of Object.entries(shortcutInputs) as [
    ShortcutKey,
    HTMLInputElement,
  ][]) {
    const isActive = active && key === recordingKey;
    input.readOnly = active;
    input.classList.toggle("is-recording", isActive);
    input.parentElement?.classList.toggle("is-recording", isActive);
    const caps = keycapsFor(input);
    if (caps) {
      if (isActive) {
        fillKeycaps(caps, [], { prompt: RECORD_PROMPT });
      } else {
        fillKeycaps(caps, formatAccelerator(config[key], isMac));
      }
    }
  }
  shortcutLive.textContent = active ? "正在录制，请按下组合键，按 Esc 取消" : "";
  defaultShortcutsButton.disabled = active;
}

function detachRecordingListeners(): void {
  document.removeEventListener("keydown", onRecordingKeyDown, true);
  document.removeEventListener("keyup", onRecordingKeyUp, true);
  document.removeEventListener("focusout", onRecordingFocusOut, true);
  window.removeEventListener("blur", onWindowBlur);
  document.removeEventListener("visibilitychange", onVisibilityChange);
}

function clearRecordingState(): void {
  detachRecordingListeners();
  recordingKey = null;
  recordingButton = null;
  setRecordingUi(false);
  setRecordHint(null);
}

async function startRecording(
  key: ShortcutKey,
  button: HTMLButtonElement,
): Promise<void> {
  if (recordingKey || recordingPending) {
    return;
  }
  recordingPending = true;
  button.focus();
  setRecordHint(null);

  try {
    const status = await api.setShortcutRecording(true);
    if (status.reset_error || status.toggle_error) {
      await api.setShortcutRecording(false).catch(() => undefined);
      setRecordHint("无法暂停全局快捷键，请稍后重试。");
      return;
    }
    if (!document.hasFocus() || document.activeElement !== button) {
      await api.setShortcutRecording(false).catch(() => undefined);
      return;
    }

    recordingKey = key;
    recordingButton = button;
    setRecordingUi(true);
    button.focus();
    document.addEventListener("keydown", onRecordingKeyDown, true);
    document.addEventListener("keyup", onRecordingKeyUp, true);
    document.addEventListener("focusout", onRecordingFocusOut, true);
    window.addEventListener("blur", onWindowBlur);
    document.addEventListener("visibilitychange", onVisibilityChange);
  } catch (error) {
    console.error("Time4Rest failed to suspend shortcuts", error);
    setRecordHint("无法暂停全局快捷键，请稍后重试。");
  } finally {
    recordingPending = false;
  }
}

async function cancelRecording(): Promise<void> {
  if (!recordingKey) {
    return;
  }
  clearRecordingState();
  try {
    const status = await api.setShortcutRecording(false);
    if (status.reset_error || status.toggle_error) {
      setRecordHint("恢复全局快捷键失败；关闭设置时会再次重试。");
    }
  } catch (error) {
    console.error("Time4Rest failed to restore shortcuts", error);
    setRecordHint("恢复全局快捷键失败；关闭设置时会再次重试。");
  }
}

async function finishRecording(accelerator: string): Promise<void> {
  const key = recordingKey;
  if (!key) {
    return;
  }
  clearRecordingState();

  let restored = true;
  try {
    const status = await api.setShortcutRecording(false);
    restored = !status.reset_error && !status.toggle_error;
  } catch (error) {
    restored = false;
    console.error("Time4Rest failed to restore shortcuts", error);
  }

  config[key] = accelerator;
  renderShortcutInput(shortcutInputs[key], accelerator);
  if (!restored) {
    setRecordHint("快捷键已录入；保存配置时会重试恢复全局注册。");
  }
  touch(0);
}

function onRecordingKeyDown(event: KeyboardEvent): void {
  if (!recordingKey) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();

  if (event.code === "Escape" || event.key === "Escape") {
    void cancelRecording();
    return;
  }
  if (isModifierCode(event.code)) {
    renderLiveModifiers(event);
    return;
  }

  const accelerator = acceleratorFromKeyboardEvent(event, isMac);
  if (!accelerator) {
    setRecordHint("暂不支持该按键，请使用字母、数字、F1–F12、方向键或常用标点。");
    return;
  }
  if (!isSafeAccelerator(accelerator)) {
    setRecordHint("快捷键需包含 Command/Ctrl 或 Alt；仅 Shift 不能作为全局快捷键。");
    return;
  }
  void finishRecording(accelerator);
}

function onRecordingKeyUp(event: KeyboardEvent): void {
  if (recordingKey) {
    renderLiveModifiers(event);
  }
}

function onRecordingFocusOut(event: FocusEvent): void {
  if (recordingKey && event.target === recordingButton) {
    void cancelRecording();
  }
}

function onWindowBlur(): void {
  void cancelRecording();
}

function onVisibilityChange(): void {
  if (document.hidden) {
    void cancelRecording();
  }
}

function bindAccelerator(
  input: HTMLInputElement,
  key: ShortcutKey,
): void {
  input.addEventListener("change", () => {
    const value = input.value.trim();
    if (!value || !isSafeAccelerator(value)) {
      renderShortcutInput(input, config[key]);
      setRecordHint("快捷键需包含 Command/Ctrl 或 Alt；仅 Shift 不能作为全局快捷键。");
      return;
    }
    config[key] = value;
    renderShortcutInput(input, value);
    setRecordHint(null);
    touch(0);
  });
}

cycleRange.addEventListener("input", () => {
  config.cycle_minutes = Number.parseInt(cycleRange.value, 10);
  cycleValue.value = `${config.cycle_minutes} 分钟`;
  markPreset();
  touch();
});

for (const button of presetButtons) {
  button.addEventListener("click", () => {
    const minutes = Number.parseInt(button.dataset.minutes ?? "", 10);
    if (!Number.isFinite(minutes)) {
      return;
    }
    config.cycle_minutes = minutes;
    cycleRange.value = String(minutes);
    cycleValue.value = `${minutes} 分钟`;
    markPreset();
    touch(0);
  });
}

thicknessRange.addEventListener("input", () => {
  config.thickness_px = Number.parseInt(thicknessRange.value, 10);
  thicknessValue.value = `${config.thickness_px} px`;
  touch();
});

opacityRange.addEventListener("input", () => {
  config.opacity = Number.parseFloat(opacityRange.value);
  opacityValue.value = `${Math.round(config.opacity * 100)}%`;
  touch();
});

for (const button of edgeButtons) {
  button.addEventListener("click", () => {
    const edge = button.dataset.edge;
    if (edge === "top" || edge === "bottom") {
      setEdge(edge);
    }
  });
}

for (const button of effectButtons) {
  button.addEventListener("click", () => {
    const effect = button.dataset.effect;
    if (effect === "glow" || effect === "snow" || effect === "rain") {
      setOvertimeEffect(effect);
    }
  });
}

for (const button of recordButtons) {
  button.addEventListener("click", () => {
    const key = button.dataset.shortcut;
    if (key !== "reset_shortcut" && key !== "toggle_hide_shortcut") {
      return;
    }
    if (recordingKey === key) {
      void cancelRecording();
    } else if (!recordingKey) {
      void startRecording(key, button);
    }
  });
}

defaultShortcutsButton.addEventListener("click", () => {
  void (async () => {
    if (recordingKey) {
      await cancelRecording();
    }
    config.reset_shortcut = DEFAULT_RESET_SHORTCUT;
    config.toggle_hide_shortcut = DEFAULT_TOGGLE_HIDE_SHORTCUT;
    renderShortcutInput(resetShortcutInput, DEFAULT_RESET_SHORTCUT);
    renderShortcutInput(toggleShortcutInput, DEFAULT_TOGGLE_HIDE_SHORTCUT);
    setRecordHint(null);
    touch(0);
  })();
});

bindAccelerator(resetShortcutInput, "reset_shortcut");
bindAccelerator(toggleShortcutInput, "toggle_hide_shortcut");

autostartCheckbox.addEventListener("change", () => {
  config.launch_at_login = autostartCheckbox.checked;
  touch(0);
});

closeButton.addEventListener("click", () => {
  void api.hideSettingsWindow();
});

document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") {
    return;
  }
  if (document.activeElement instanceof HTMLInputElement) {
    document.activeElement.blur();
    return;
  }
  void api.hideSettingsWindow();
});

async function load(): Promise<void> {
  try {
    config = await api.getConfig();
    renderConfig();
    renderCount(await api.getState());
    await refreshShortcutStatus();

    await onTick(renderCount);
    await onConfigChanged((next) => {
      if (saving || saveTimer !== undefined) {
        return;
      }
      if (recordingKey) {
        void cancelRecording();
        return;
      }
      if (document.activeElement instanceof HTMLInputElement) {
        return;
      }
      config = next;
      renderConfig();
      void refreshShortcutStatus();
    });
  } catch (error) {
    console.error("Time4Rest settings failed to load", error);
    setStatus("本地服务未就绪");
  }
}

void load();
