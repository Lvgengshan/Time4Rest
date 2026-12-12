import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Edge = "top" | "bottom";
export type Phase = "green" | "yellow" | "overtime";
export type OvertimeEffect = "glow" | "snow" | "rain";

export interface AppConfig {
  cycle_minutes: number;
  edge: Edge;
  thickness_px: number;
  opacity: number;
  overtime_effect: OvertimeEffect;
  launch_at_login: boolean;
  reset_shortcut: string;
  toggle_hide_shortcut: string;
  sleep_reset_threshold_sec: number;
}

export interface TimerSnapshot {
  elapsed_sec: number;
  target_sec: number;
  overtime_sec: number;
  progress: number;
  phase: Phase;
  is_overtime: boolean;
  is_paused: boolean;
  is_visible: boolean;
  today_rest_count: number;
}

export interface ShortcutStatus {
  reset_registered: boolean;
  toggle_registered: boolean;
  reset_error: string | null;
  toggle_error: string | null;
}

export const api = {
  getState: () => invoke<TimerSnapshot>("get_state"),
  getConfig: () => invoke<AppConfig>("get_config"),
  updateConfig: (patch: AppConfig) =>
    invoke<AppConfig>("update_config", { patch }),
  resetTimer: () => invoke<TimerSnapshot>("reset_timer"),
  togglePause: () => invoke<TimerSnapshot>("toggle_pause"),
  toggleVisibility: () => invoke<TimerSnapshot>("toggle_visibility"),
  hideSettingsWindow: () => invoke<void>("hide_settings_window"),
  getShortcutStatus: () => invoke<ShortcutStatus>("get_shortcut_status"),
  setShortcutRecording: (recording: boolean) =>
    invoke<ShortcutStatus>("set_shortcut_recording", { recording }),
};

export function onTick(
  handler: (snapshot: TimerSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<TimerSnapshot>("timer:tick", (event) => handler(event.payload));
}

export function onConfigChanged(
  handler: (config: AppConfig) => void,
): Promise<UnlistenFn> {
  return listen<AppConfig>("config:changed", (event) =>
    handler(event.payload),
  );
}
