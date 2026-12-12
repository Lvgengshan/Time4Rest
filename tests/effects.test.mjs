import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import ts from "typescript";

const source = readFileSync(new URL("../src/scripts/effects.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext },
});
const { EdgeEffects } = await import(`data:text/javascript,${encodeURIComponent(outputText)}`);

function setup(t, { reducedMotion = false, contextAvailable = true } = {}) {
  const resize = new EventTarget();
  const motion = Object.assign(new EventTarget(), { matches: reducedMotion });
  const dark = Object.assign(new EventTarget(), { matches: false });
  const doc = Object.assign(new EventTarget(), { hidden: false });
  const frames = new Map();
  const classList = new Set();
  const counts = { requested: 0, painted: 0, sized: 0, measured: 0 };
  let width = 1;
  let height = 1;
  const ctx = {
    setTransform() {},
    clearRect() { counts.painted++; },
    createLinearGradient: () => ({ addColorStop() {} }),
    createRadialGradient: () => ({ addColorStop() {} }),
    fillRect() { counts.painted++; },
    beginPath() {},
    moveTo() {},
    lineTo() {},
    stroke() { counts.painted++; },
  };
  const canvas = {
    getContext: () => contextAvailable ? ctx : null,
    classList: { add: (value) => classList.add(value), remove: (value) => classList.delete(value) },
    get clientWidth() { counts.measured++; return 1000; },
    get clientHeight() { counts.measured++; return 220; },
    get width() { return width; },
    set width(value) { counts.sized++; width = value; },
    get height() { return height; },
    set height(value) { counts.sized++; height = value; },
  };

  const win = Object.assign(resize, {
    devicePixelRatio: 2,
    matchMedia: (query) => query.includes("reduced-motion") ? motion : dark,
  });
  const globals = {
    window: win,
    document: doc,
    requestAnimationFrame(callback) {
      const id = counts.requested++;
      frames.set(id, callback);
      return id;
    },
    cancelAnimationFrame(id) { frames.delete(id); },
  };
  const previous = new Map(Object.keys(globals).map((name) =>
    [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
  Object.assign(globalThis, globals);
  t.after(() => {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else delete globalThis[name];
    }
  });

  return {
    win, doc, motion, dark, frames, canvas, counts,
    effects: new EdgeEffects(canvas),
    frame(now) {
      assert.equal(frames.size, 1);
      const [[id, callback]] = frames;
      frames.delete(id);
      callback(now);
    },
  };
}

test("idle tick and resize perform no canvas work", (t) => {
  const { effects, win, counts } = setup(t);
  for (let second = 0; second < 100; second++) {
    effects.update({ overtime: false, overtimeSec: second });
    win.dispatchEvent(new Event("resize"));
  }
  assert.deepEqual(counts, { requested: 0, painted: 0, sized: 0, measured: 0 });
});

test("overtime retains one pending frame and frees its bitmap on stop", (t) => {
  const { effects, win, canvas, counts, frames, frame } = setup(t);
  effects.update({ overtime: true });
  assert.equal(frames.size, 1);
  assert.deepEqual([canvas.width, canvas.height], [2000, 440]);
  const measurements = counts.measured;
  for (let second = 1; second <= 5; second++) {
    effects.update({ overtimeSec: second });
    frame(second * 1000);
  }
  assert.equal(counts.measured, measurements);
  assert.ok(counts.painted > 0);

  effects.update({ overtime: false });
  assert.equal(frames.size, 0);
  assert.deepEqual([canvas.width, canvas.height], [1, 1]);
  const stopped = { ...counts };
  effects.update({ overtime: false, overtimeSec: 180, edge: "bottom" });
  win.dispatchEvent(new Event("resize"));
  assert.deepEqual(counts, stopped);

  effects.update({ overtime: true });
  assert.equal(frames.size, 1);
  assert.deepEqual([canvas.width, canvas.height], [2000, 440]);
  win.devicePixelRatio = 1.25;
  frame(6000);
  assert.deepEqual([canvas.width, canvas.height], [1250, 275]);
});

test("reduced motion cancels frame ID zero and never redraws Canvas", (t) => {
  const { effects, motion, dark, canvas, counts, frames, win } = setup(t);
  effects.update({ overtime: true });
  assert.ok(frames.has(0));
  motion.matches = true;
  motion.dispatchEvent(new Event("change"));
  assert.equal(frames.size, 0);
  assert.deepEqual([canvas.width, canvas.height], [1, 1]);
  const stopped = { ...counts };
  effects.update({ overtimeSec: 181, effect: "snow" });
  win.dispatchEvent(new Event("resize"));
  dark.dispatchEvent(new Event("change"));
  assert.deepEqual(counts, stopped);
  motion.matches = false;
  motion.dispatchEvent(new Event("change"));
  assert.equal(frames.size, 1);
});

test("an initially hidden document waits for the foreground", (t) => {
  const { effects, doc, frames, canvas, counts } = setup(t);
  doc.hidden = true;
  effects.update({ overtime: true });
  assert.equal(counts.requested, 0);
  doc.hidden = false;
  doc.dispatchEvent(new Event("visibilitychange"));
  assert.equal(frames.size, 1);
  doc.hidden = true;
  doc.dispatchEvent(new Event("visibilitychange"));
  assert.equal(frames.size, 0);
  assert.deepEqual([canvas.width, canvas.height], [1, 1]);
});

test("reduced motion at startup and missing Canvas 2D never schedule frames", async (t) => {
  for (const options of [{ reducedMotion: true }, { contextAvailable: false }]) {
    await t.test(JSON.stringify(options), (t) => {
      const { effects, counts } = setup(t, options);
      effects.update({ overtime: true, overtimeSec: 200 });
      assert.deepEqual(counts, { requested: 0, painted: 0, sized: 0, measured: 0 });
    });
  }
});

test("switching to snow and rain paints particles on the first frame", (t) => {
  const { effects, counts, frame } = setup(t);
  effects.update({ overtime: true, effect: "snow" });
  frame(1000);
  const afterSnow = counts.painted;
  assert.ok(afterSnow > 2, "snow should paint halo and seeded flakes immediately");

  effects.update({ effect: "rain" });
  frame(2000);
  assert.ok(counts.painted > afterSnow + 2, "rain should paint halo and seeded streaks immediately");
});
