import {
  api,
  onConfigChanged,
  onTick,
  type AppConfig,
  type TimerSnapshot,
} from "./ipc";

const root = document.documentElement;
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
