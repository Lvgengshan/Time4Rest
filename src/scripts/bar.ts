import {
  api,
  onConfigChanged,
  onTick,
  type AppConfig,
  type TimerSnapshot,
} from "./ipc";

import { EdgeEffects } from "./effects";

const root = document.documentElement;
const canvas = document.getElementById("effect-canvas") as HTMLCanvasElement;
const effects = new EdgeEffects(canvas);
let thickness = 4;
let lastProgress: string | undefined;

function applySnapshot(snapshot: TimerSnapshot): void {
  const ratio = Math.max(0, Math.min(snapshot.progress, 1));
  const progress = ratio.toFixed(4);
  if (lastProgress !== progress) {
    root.style.setProperty("--bar-progress", progress);
    lastProgress = progress;
  }
  if (root.dataset.phase !== snapshot.phase) {
    root.dataset.phase = snapshot.phase;
  }
  const paused = String(snapshot.is_paused);
  if (root.dataset.paused !== paused) {
    root.dataset.paused = paused;
  }
  effects.update({
    overtime: snapshot.is_overtime && !snapshot.is_paused && snapshot.is_visible,
    overtimeSec: snapshot.overtime_sec,
  });
  const overtimeSec = String(snapshot.overtime_sec);
  if (root.dataset.overtimeSec !== overtimeSec) {
    root.dataset.overtimeSec = overtimeSec;
  }
}

function applyConfig(config: AppConfig): void {
  root.style.setProperty("--bar-height", `${config.thickness_px}px`);
  root.style.setProperty("--bar-opacity", String(config.opacity));
  root.dataset.edge = config.edge;
  root.dataset.effect = config.overtime_effect;
  thickness = config.thickness_px;
  effects.update({
    edge: config.edge,
    effect: config.overtime_effect,
    barHeight: thickness,
  });
}

async function boot(): Promise<void> {
  applyConfig(await api.getConfig());
  applySnapshot(await api.getState());
  await onTick(applySnapshot);
  await onConfigChanged(applyConfig);
}

void boot().catch((error: unknown) => {
  // The bar must stay silent even if IPC is temporarily unavailable.
  console.error("Time4Rest bar failed to initialise", error);
});
