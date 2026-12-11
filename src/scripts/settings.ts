import {
  api,
  onConfigChanged,
  onTick,
  type AppConfig,
  type Edge,
  type OvertimeEffect,
  type TimerSnapshot,
} from "./ipc";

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

const FALLBACK_CONFIG: AppConfig = {
  cycle_minutes: 45,
  edge: "top",
  thickness_px: 4,
  opacity: 0.85,
  overtime_effect: "glow",
  launch_at_login: false,
  reset_shortcut: "CommandOrControl+Shift+R",
  toggle_hide_shortcut: "CommandOrControl+Shift+H",
  sleep_reset_threshold_sec: 300,
};

let config: AppConfig = { ...FALLBACK_CONFIG };
let revision = 0;
let saveTimer: number | undefined;
let saving = false;
let dirty = false;

const ACCELERATOR_PATTERN = /^[A-Za-z0-9+]+$/;

function setStatus(message: string): void {
  saveStatus.textContent = message;
}

function markPreset(): void {
  for (const button of presetButtons) {
    const minutes = Number.parseInt(button.dataset.minutes ?? "", 10);
    button.classList.toggle("is-active", minutes === config.cycle_minutes);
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

  resetShortcutInput.value = config.reset_shortcut;
  toggleShortcutInput.value = config.toggle_hide_shortcut;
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

function bindAccelerator(
  input: HTMLInputElement,
  key: "reset_shortcut" | "toggle_hide_shortcut",
): void {
  input.addEventListener("change", () => {
    const value = input.value.trim();
    if (!value || !value.includes("+") || !ACCELERATOR_PATTERN.test(value)) {
      input.value = config[key];
      setStatus("快捷键格式无效");
      return;
    }
    config[key] = value;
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
