/**
 * Overtime edge particles — zero-dependency Canvas 2D.
 *
 * Runs requestAnimationFrame ONLY while `active` (overtime, not paused,
 * visible, motion allowed). Any other state cancels the frame loop and clears
 * the canvas immediately, so the idle cost is zero.
 */
import type { Edge, OvertimeEffect } from "./ipc";

export interface EffectState {
  /** is_overtime && !is_paused && is_visible */
  overtime: boolean;
  edge: Edge;
  effect: OvertimeEffect;
  overtimeSec: number;
  barHeight: number;
}

interface Particle {
  x: number; // 0..1 of canvas width
  d: number; // distance travelled away from the edge, px (negative = delayed)
  speed: number; // px / s
  size: number;
  phase: number;
  sway: number;
  alpha: number;
  hue: number; // 0..1 palette mix
}

const FRAME_MS = 1000 / 30;
const BASE_COUNT: [number, number] = [24, 34];
const BUSY_COUNT: [number, number] = [48, 66];
const RAMP_START = 120; // seconds before escalating to busy tier
const RAMP_LEN = 60; // seconds to glide from sparse to busy
const DEPTH_NEAR = 190;
const DEPTH_FAR = 220;

// Theme-adaptive palettes calibrated for strong peripheral legibility on both
// bright white windows and dark desktops without feeling harsh.
const PALETTE_LIGHT = {
  glowA: [224, 102, 74],
  glowB: [232, 168, 78],
  snowA: [72, 128, 198],
  snowB: [118, 168, 224],
  rain: [58, 114, 178],
};
const PALETTE_DARK = {
  glowA: [216, 240, 234],
  glowB: [122, 178, 226],
  snowA: [240, 248, 255],
  snowB: [198, 224, 250],
  rain: [190, 222, 252],
};

const COLORS = { ...PALETTE_LIGHT };

const rand = (a: number, b: number) => a + Math.random() * (b - a);
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
const smooth = (t: number) => t * t * (3 - 2 * t);

export class EdgeEffects {
  private readonly ctx: CanvasRenderingContext2D | null;
  private readonly motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  private readonly dark = window.matchMedia("(prefers-color-scheme: dark)");
  private readonly state: EffectState = {
    overtime: false,
    edge: "top",
    effect: "glow",
    overtimeSec: 0,
    barHeight: 4,
  };
  private particles: Particle[] = [];
  private raf: number | undefined;
  private lastFrame = 0;
  private w = 0;
  private h = 0;
  private dpr = 1;

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d");
    window.addEventListener("resize", () => {
      if (this.raf !== undefined) this.resize();
    });
    document.addEventListener("visibilitychange", () => this.sync());
    this.motion.addEventListener("change", () => this.sync());
    this.applyTheme();
    this.dark.addEventListener("change", () => this.applyTheme());
  }

  private applyTheme(): void {
    Object.assign(COLORS, this.dark.matches ? PALETTE_DARK : PALETTE_LIGHT);
  }

  update(next: Partial<EffectState>): void {
    const prevEffect = this.state.effect;
    const prevEdge = this.state.edge;
    Object.assign(this.state, next);
    if (prevEffect !== this.state.effect || prevEdge !== this.state.edge) {
      this.particles = [];
    }
    this.sync();
  }

  private sync(): void {
    if (!this.ctx || !this.state.overtime || this.motion.matches || document.hidden) {
      this.stop();
      return;
    }
    if (this.raf === undefined) {
      this.lastFrame = 0;
      this.resize();
      this.canvas.classList.add("is-on");
      this.raf = requestAnimationFrame(this.loop);
    }
  }

  private stop(): void {
    if (this.raf === undefined) return;
    cancelAnimationFrame(this.raf);
    this.raf = undefined;
    this.particles = [];
    this.canvas.classList.remove("is-on");
    // Resetting the dimensions clears the bitmap and releases its storage.
    this.canvas.width = 1;
    this.canvas.height = 1;
    this.w = 0;
    this.h = 0;
  }

  private resize(): void {
    const w = this.canvas.clientWidth;
    const h = this.canvas.clientHeight;
    const dpr = Math.min(window.devicePixelRatio || 1, 3);
    if (w === this.w && h === this.h && dpr === this.dpr) return;
    this.w = w;
    this.h = h;
    this.dpr = dpr;
    this.canvas.width = Math.max(1, Math.round(w * dpr));
    this.canvas.height = Math.max(1, Math.round(h * dpr));
  }

  /** 0 = initial overtime tier (0–120 s), 1 = escalated tier (>180 s). */
  private intensity(): number {
    return smooth(clamp01((this.state.overtimeSec - RAMP_START) / RAMP_LEN));
  }

  private depth(): number {
    const max = Math.max(0, this.h - this.state.barHeight);
    return Math.min(max, lerp(DEPTH_NEAR, DEPTH_FAR, this.intensity()));
  }

  private targetCount(): number {
    const t = this.intensity();
    const lo = lerp(BASE_COUNT[0], BUSY_COUNT[0], t);
    const hi = lerp(BASE_COUNT[1], BUSY_COUNT[1], t);
    // Slow "breathing" of the count inside the tier range keeps it organic.
    const wobble = 0.5 + 0.5 * Math.sin(performance.now() / 9000);
    const widthScale = Math.max(0.85, Math.min(1.6, (this.w || 1440) / 1440));
    const base = lerp(lo, hi, wobble) * widthScale;
    const mult = this.state.effect === "rain" ? 0.9 : this.state.effect === "snow" ? 1.2 : 1;
    return Math.round(base * mult);
  }

  private spawn(immediate = false): Particle {
    const e = this.state.effect;
    const base: Particle = {
      x: Math.random(),
      d: immediate ? rand(6, 130) : -rand(0, 1.4) * 28,
      speed: 18,
      size: 2.0,
      phase: rand(0, Math.PI * 2),
      sway: 0,
      alpha: rand(0.7, 1.0),
      hue: Math.random(),
    };
    if (e === "glow") {
      base.speed = rand(12, 24);
      base.size = rand(1.8, 3.8);
      base.alpha = rand(0.72, 1.0);
    } else if (e === "snow") {
      base.speed = rand(14, 30);
      base.size = rand(2.0, 4.2);
      base.sway = rand(10, 22);
      base.alpha = rand(0.72, 1.0);
    } else {
      // hue doubles as depth layer: far drops are short, slow and faint,
      // near drops longer, faster and a touch brighter.
      const z = base.hue;
      base.speed = lerp(58, 108, z) * rand(0.9, 1.1);
      base.size = lerp(9, 22, z); // streak length
      base.alpha = lerp(0.32, 0.8, z) * rand(0.85, 1);
      base.d = immediate ? rand(8, 150) : -rand(0, 1.2) * 50;
    }
    return base;
  }

  private loop = (now: number): void => {
    this.raf = requestAnimationFrame(this.loop);
    if (now - this.lastFrame < FRAME_MS - 1) return;
    if (Math.min(window.devicePixelRatio || 1, 3) !== this.dpr) this.resize();
    const dt = this.lastFrame ? Math.min((now - this.lastFrame) / 1000, 0.1) : FRAME_MS / 1000;
    this.lastFrame = now;
    this.step(dt);
    this.draw(now);
  };

  private step(dt: number): void {
    const depth = this.depth();
    const target = this.targetCount();
    const reach = depth;
    // Seed visible particles immediately when starting or switching effects.
    if (this.particles.length === 0 && target > 0) {
      const seed = Math.max(8, Math.round(target * 0.8));
      for (let i = 0; i < seed; i++) {
        this.particles.push(this.spawn(true));
      }
    }
    for (const p of this.particles) {
      p.d += p.speed * dt;
      if (p.d > reach) Object.assign(p, this.spawn());
    }
    if (this.particles.length < target && Math.random() < 0.6) {
      this.particles.push(this.spawn());
    } else if (this.particles.length > target + 4) {
      // Retire the oldest gently: push it past the fade zone.
      let far = this.particles[0];
      for (const p of this.particles) if (p.d > far.d) far = p;
      far.d = reach;
      this.particles.splice(this.particles.indexOf(far), 1);
    }
  }

  private draw(now: number): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const { w, h, dpr } = this;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const top = this.state.edge === "top";
    const dir = top ? 1 : -1;
    const originY = top ? this.state.barHeight : h - this.state.barHeight;
    const depth = this.depth();

    if (depth === 0) return;
    this.drawHalo(ctx, top, originY, dir, now);

    const effect = this.state.effect;
    for (const p of this.particles) {
      if (p.d < 0) continue;
      const k = p.d / depth;
      // Stay legible through 60% of the band, then smoothly fade out.
      const out = 1 - smooth(clamp01((k - 0.6) / 0.4));
      const inn = clamp01(p.d / 8);
      let a = p.alpha * out * inn;
      if (a <= 0.004) continue;
      const y = originY + dir * p.d;
      const t = now / 1000;
      const px = p.x * w;

      if (effect === "glow") {
        a *= 0.8 + 0.2 * Math.sin(t * 1.8 + p.phase);
        const x = px + Math.sin(t * 0.55 + p.phase) * 10;
        const c = mix(COLORS.glowA, COLORS.glowB, p.hue);
        const r = p.size * 3.4;
        const g = ctx.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, rgba(c, Math.min(1, a)));
        g.addColorStop(0.38, rgba(c, a * 0.52));
        g.addColorStop(1, rgba(c, 0));
        ctx.fillStyle = g;
        ctx.fillRect(x - r, y - r, r * 2, r * 2);
      } else if (effect === "snow") {
        const x = px + Math.sin(t * 0.95 + p.phase) * p.sway;
        const c = mix(COLORS.snowA, COLORS.snowB, p.hue);
        const r = p.size * 2.3;
        const g = ctx.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, rgba(c, Math.min(1, a)));
        g.addColorStop(0.45, rgba(c, a * 0.72));
        g.addColorStop(0.75, rgba(c, a * 0.28));
        g.addColorStop(1, rgba(c, 0));
        ctx.fillStyle = g;
        ctx.fillRect(x - r, y - r, r * 2, r * 2);
      } else {
        // Soft streak: a gradient from a transparent tail to a gentle head,
        // moving along one consistent slight diagonal with a faint wind drift.
        const z = p.hue;
        const slant = 0.14;
        const drift = Math.sin(t * 0.6 + p.phase) * 3;
        const hx = px + p.d * slant + drift;
        const len = p.size;
        const tx = hx - len * slant;
        const ty = y - len * dir;
        const g = ctx.createLinearGradient(tx, ty, hx, y);
        g.addColorStop(0, rgba(COLORS.rain, 0));
        g.addColorStop(0.55, rgba(COLORS.rain, a * 0.45));
        g.addColorStop(1, rgba(COLORS.rain, a));
        ctx.strokeStyle = g;
        ctx.lineWidth = lerp(0.8, 1.35, z);
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(tx, ty);
        ctx.lineTo(hx, y);
        ctx.stroke();
      }
    }
  }

  /** Noticeable yet gentle ambient glow hugging the screen edge, decaying inward. */
  private drawHalo(
    ctx: CanvasRenderingContext2D,
    top: boolean,
    originY: number,
    dir: number,
    now: number,
  ): void {
    const effect = this.state.effect;
    const c =
      effect === "snow" ? COLORS.snowA : effect === "rain" ? COLORS.rain : COLORS.glowA;
    const breathe = 0.82 + 0.18 * Math.sin(now / 1000 / 4 * Math.PI * 2);
    const peak = (effect === "glow" ? 0.32 : 0.28) * breathe;
    const reach = Math.min(58 + this.intensity() * 26, this.h - this.state.barHeight);
    const edgeY = top ? 0 : this.h;
    const endY = originY + dir * reach;
    const g = ctx.createLinearGradient(0, edgeY, 0, endY);
    g.addColorStop(0, rgba(c, peak));
    g.addColorStop(0.4, rgba(c, peak * 0.45));
    g.addColorStop(1, rgba(c, 0));
    ctx.fillStyle = g;
    ctx.fillRect(0, top ? 0 : this.h - reach - this.state.barHeight, this.w, reach + this.state.barHeight);
  }
}

function mix(a: number[], b: number[], t: number): number[] {
  return [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
}

function rgba(c: number[], a: number): string {
  return `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${a.toFixed(3)})`;
}
