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
let lastProgress: string | undefined;

function applySnapshot(snapshot: TimerSnapshot): void {
  const visible = String(snapshot.is_visible);
  if (root.dataset.visible !== visible) {
    root.dataset.visible = visible;
  }
  if (!snapshot.is_visible) {
    effects.update({ overtime: false });
    return;
  }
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
    overtime: snapshot.is_overtime && !snapshot.is_paused,
    overtimeSec: snapshot.overtime_sec,
  });
}

function applyConfig(config: AppConfig): void {
  root.style.setProperty("--bar-height", `${config.thickness_px}px`);
  root.style.setProperty("--bar-opacity", String(config.opacity));
  root.dataset.edge = config.edge;
  root.dataset.effect = config.overtime_effect;
  effects.update({
    edge: config.edge,
    effect: config.overtime_effect,
    barHeight: config.thickness_px,
  });
}

async function boot(): Promise<void> {
  let receivedConfig = false;
  let receivedTick = false;
  await Promise.all([
    onConfigChanged((config) => {
      receivedConfig = true;
      applyConfig(config);
    }),
    onTick((snapshot) => {
      receivedTick = true;
      applySnapshot(snapshot);
    }),
  ]);
  const [config, snapshot] = await Promise.all([api.getConfig(), api.getState()]);
  if (!receivedConfig) applyConfig(config);
  if (!receivedTick) applySnapshot(snapshot);
}

void boot().catch((error: unknown) => {
  // The bar must stay silent even if IPC is temporarily unavailable.
  console.error("Time4Rest bar failed to initialise", error);
});
