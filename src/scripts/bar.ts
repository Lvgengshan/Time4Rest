import {
  api,
  onConfigChanged,
  onTick,
  type AppConfig,
  type TimerSnapshot,
} from "./ipc";

const root = document.documentElement;

function applySnapshot(snapshot: TimerSnapshot): void {
  const ratio = Math.max(0, Math.min(snapshot.progress, 1));
  root.style.setProperty("--bar-progress", ratio.toFixed(4));
  root.style.setProperty("--elapsed-min", String(Math.floor(snapshot.elapsed_sec / 60)));
  root.style.setProperty("--target-min", String(Math.floor(snapshot.target_sec / 60)));
  root.style.setProperty("--rest-count", String(snapshot.today_rest_count));
  root.dataset.phase = snapshot.phase;
  root.dataset.paused = String(snapshot.is_paused);
  root.dataset.visible = String(snapshot.is_visible);
  root.dataset.overtime = String(snapshot.is_overtime);
}

function applyConfig(config: AppConfig): void {
  root.style.setProperty("--bar-height", `${config.thickness_px}px`);
  root.style.setProperty("--bar-opacity", String(config.opacity));
  root.dataset.edge = config.edge;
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
