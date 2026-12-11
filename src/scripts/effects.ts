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
  hue: number; // 0..1 palette mix (glow)
}

const FRAME_MS = 1000 / 30;
const BASE_COUNT: [number, number] = [8, 12];
const BUSY_COUNT: [number, number] = [20, 30];
const RAMP_START = 180; // seconds
const RAMP_LEN = 60; // seconds to glide from sparse to busy
const DEPTH_NEAR = 160;
const DEPTH_FAR = 220;

// Glow follows the bar palette: B (coral/amber) on light systems, F (pale
// teal / steel blue) on dark systems where the overtime strip is deep teal.
const GLOW_LIGHT = { a: [224, 122, 95], b: [229, 184, 118] };
const GLOW_DARK = { a: [204, 227, 222], b: [107, 154, 196] };

const COLORS = {
  glowA: GLOW_LIGHT.a,
  glowB: GLOW_LIGHT.b,
  snow: [226, 238, 250],
  rain: [190, 212, 232],
};

const rand = (a: number, b: number) => a + Math.random() * (b - a);
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
const smooth = (t: number) => t * t * (3 - 2 * t);

export class EdgeEffects {
  private readonly ctx: CanvasRenderingContext2D | null;
  private readonly motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  private readonly dark = window.matchMedia("(prefers-color-scheme: dark)");
  private state: EffectState = {
    overtime: false,
    edge: "top",
    effect: "glow",
    overtimeSec: 0,
    barHeight: 4,
  };
  private particles: Particle[] = [];
  private raf = 0;
  private running = false;
  private lastFrame = 0;
  private w = 0;
  private h = 0;
  private dpr = 1;

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d");
    window.addEventListener("resize", () => this.resize());
    this.motion.addEventListener("change", () => this.sync());
    this.applyTheme();
    this.dark.addEventListener("change", () => {
      this.applyTheme();
      if (this.motion.matches) this.sync();
    });
  }

  private applyTheme(): void {
    const g = this.dark.matches ? GLOW_DARK : GLOW_LIGHT;
    COLORS.glowA = g.a;
    COLORS.glowB = g.b;
  }

  update(next: Partial<EffectState>): void {
    const prevEffect = this.state.effect;
    const prevEdge = this.state.edge;
    this.state = { ...this.state, ...next };
    if (prevEffect !== this.state.effect || prevEdge !== this.state.edge) {
      this.particles = [];
    }
    this.sync();
  }

  private sync(): void {
    const wanted = this.state.overtime;
    if (!wanted) {
      this.stop();
      return;
    }
    this.resize();
    if (this.motion.matches) {
      // Reduced motion: no frame loop, only a still, faint edge halo.
      this.cancelFrame();
      this.running = false;
      this.canvas.classList.add("is-on");
      this.draw(0, true);
      return;
    }
    if (!this.running) {
      this.running = true;
      this.lastFrame = 0;
      this.particles = [];
      this.canvas.classList.add("is-on");
      this.raf = requestAnimationFrame(this.loop);
    }
  }

  private stop(): void {
    this.cancelFrame();
    this.running = false;
    this.particles = [];
    this.canvas.classList.remove("is-on");
    this.clear();
  }

  private cancelFrame(): void {
    if (this.raf) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
    }
  }

  private clear(): void {
    if (!this.ctx) return;
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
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

  /** 0 = sparse tier (0–180 s), 1 = busy tier (>180 s), eased in between. */
  private intensity(): number {
    return smooth(clamp01((this.state.overtimeSec - RAMP_START) / RAMP_LEN));
  }

  private depth(): number {
    const max = Math.max(24, this.h - this.state.barHeight);
    return Math.min(max, lerp(DEPTH_NEAR, DEPTH_FAR, this.intensity()));
  }

  private targetCount(): number {
    const t = this.intensity();
    const lo = lerp(BASE_COUNT[0], BUSY_COUNT[0], t);
    const hi = lerp(BASE_COUNT[1], BUSY_COUNT[1], t);
    // Slow "breathing" of the count inside the tier range keeps it organic.
    const wobble = 0.5 + 0.5 * Math.sin(performance.now() / 9000);
    return Math.round(lerp(lo, hi, wobble));
  }

  private spawn(): Particle {
    const e = this.state.effect;
    const base: Particle = {
      x: Math.random(),
      d: -rand(0, 2.4) * 40, // staggered start
      speed: 14,
      size: 1.4,
      phase: rand(0, Math.PI * 2),
      sway: 0,
      alpha: rand(0.45, 0.95),
      hue: Math.random(),
    };
    if (e === "glow") {
      base.speed = rand(9, 20);
      base.size = rand(1.1, 2.6);
    } else if (e === "snow") {
      base.speed = rand(10, 24);
      base.size = rand(0.7, 2.1);
      base.sway = rand(6, 16);
      base.alpha = rand(0.35, 0.9);
    } else {
      base.speed = rand(95, 150);
      base.size = rand(8, 15); // streak length
      base.alpha = rand(0.3, 0.7);
      base.d = -rand(0, 2) * 90;
    }
    return base;
  }

  private loop = (now: number): void => {
    this.raf = requestAnimationFrame(this.loop);
    if (now - this.lastFrame < FRAME_MS - 1) return;
    const dt = this.lastFrame ? Math.min((now - this.lastFrame) / 1000, 0.1) : FRAME_MS / 1000;
    this.lastFrame = now;
    this.step(dt);
    this.draw(now, false);
  };

  private step(dt: number): void {
    const depth = this.depth();
    const target = this.targetCount();
    const reach = depth;
    for (const p of this.particles) {
      p.d += p.speed * dt;
      if (p.d > reach) Object.assign(p, this.spawn());
    }
    if (this.particles.length < target && Math.random() < 0.35) {
      this.particles.push(this.spawn());
    } else if (this.particles.length > target + 2) {
      // Retire the oldest gently: push it past the fade zone.
      let far = this.particles[0];
      for (const p of this.particles) if (p.d > far.d) far = p;
      far.d = reach;
      this.particles.splice(this.particles.indexOf(far), 1);
    }
  }

  private draw(now: number, still: boolean): void {
    const ctx = this.ctx;
    if (!ctx) return;
    this.resize();
    const { w, h, dpr } = this;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const top = this.state.edge === "top";
    const dir = top ? 1 : -1;
    const originY = top ? this.state.barHeight : h - this.state.barHeight;
    const depth = this.depth();

    this.drawHalo(ctx, top, originY, dir, now, still);
    if (still) return;

    const effect = this.state.effect;
    for (const p of this.particles) {
      if (p.d < 0) continue;
      const k = p.d / depth;
      // Linear fade-out in the last 55 %, short fade-in at the very edge.
      const out = 1 - smooth(clamp01((k - 0.45) / 0.55));
      const inn = clamp01(p.d / 10);
      let a = p.alpha * out * inn;
      if (a <= 0.004) continue;
      const y = originY + dir * p.d;
      const t = now / 1000;
      const px = p.x * w;

      if (effect === "glow") {
        a *= 0.75 + 0.25 * Math.sin(t * 1.6 + p.phase);
        const x = px + Math.sin(t * 0.5 + p.phase) * 8;
        const c = mix(COLORS.glowA, COLORS.glowB, p.hue);
        const r = p.size * 3.2;
        const g = ctx.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, rgba(c, a * 0.9));
        g.addColorStop(0.4, rgba(c, a * 0.35));
        g.addColorStop(1, rgba(c, 0));
        ctx.fillStyle = g;
        ctx.fillRect(x - r, y - r, r * 2, r * 2);
      } else if (effect === "snow") {
        const x = px + Math.sin(t * 0.9 + p.phase) * p.sway;
        ctx.fillStyle = rgba(COLORS.snow, a);
        ctx.beginPath();
        ctx.arc(x, y, p.size, 0, Math.PI * 2);
        ctx.fill();
      } else {
        const slant = 0.22; // slight diagonal
        const x = px + p.d * slant * 0.25;
        const len = p.size;
        ctx.strokeStyle = rgba(COLORS.rain, a);
        ctx.lineWidth = 0.8;
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x - len * slant * dir, y - len * dir);
        ctx.stroke();
      }
    }
  }

  /** Very faint ambient light hugging the screen edge, decaying inward. */
  private drawHalo(
    ctx: CanvasRenderingContext2D,
    top: boolean,
    originY: number,
    dir: number,
    now: number,
    still: boolean,
  ): void {
    const effect = this.state.effect;
    const c =
      effect === "snow" ? COLORS.snow : effect === "rain" ? COLORS.rain : COLORS.glowA;
    const breathe = still ? 1 : 0.85 + 0.15 * Math.sin(now / 1000 / 4 * Math.PI * 2);
    const peak = (effect === "glow" ? 0.16 : 0.12) * breathe;
    const reach = Math.min(34 + this.intensity() * 14, this.h);
    const edgeY = top ? 0 : this.h;
    const endY = originY + dir * reach;
    const g = ctx.createLinearGradient(0, edgeY, 0, endY);
    g.addColorStop(0, rgba(c, peak));
    g.addColorStop(0.35, rgba(c, peak * 0.4));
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
