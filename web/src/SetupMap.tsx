import { useEffect, useRef } from 'react';
import { MEMORY } from './league.ts';

// A drawn coast from Tripoli to Alexandria. It is scenery for the setup steps,
// not the board that games are played on.
type Point = [number, number];
type Rgb = number[];

const COAST: Point[] = [[6, 34], [10.1, 33.9], [11.1, 33.4], [13.2, 32.9], [14.3, 32.65], [15.2, 32.35], [15.7, 31.4], [16.6, 31.2], [18.5, 30.5], [19.2, 30.26], [19.7, 30.45], [20, 30.9], [20.1, 32.1], [20.6, 32.55], [21.9, 32.93], [22.7, 32.77], [23.1, 32.35], [24, 32.08], [25, 31.8], [25.2, 31.52], [25.9, 31.62], [27.2, 31.35], [28.9, 30.85], [29.9, 31.2], [30.5, 31.48], [31.8, 31.5], [32.4, 31.2], [34, 31.2], [38, 33]];
const TOWNS: [string, number, number][] = [['Tripoli', 13.2, 32.86], ['Sirte', 16.6, 31.14], ['El Agheila', 19.2, 30.2], ['Agedabia', 20.3, 30.75], ['Benghazi', 20.15, 32.06], ['Derna', 22.6, 32.7], ['Tobruk', 24, 32.02], ['Mersa Matruh', 27.2, 31.28], ['Alexandria', 29.9, 31.12]];
/** The town each step has reached. */
const STOPS = [0, 4, 6, 8];
const TOBRUK = 6;
const MOST_COUNTERS = 9;
export const PLAYER_FILLS = ['#e3d2a4', '#a9b8f2', '#a8cf9f', '#c9a0d8', '#9fd0cc'];

const PW = 2700;
const PH = 2400;
const SQUASH = 0.6;
const TURN = -0.36;
const DETAIL = 1.5;
const FLIGHT_MS = 1500;

const flat = ([lon, lat]: Point): Point => [(lon - 10) * 110, (34 - lat) * 170];
const place = (lon: number, lat: number): Point => {
  const [x, y] = flat([lon, lat]);
  const dx = x - 1300;
  const dy = y - 400;
  return [PW / 2 + dx * Math.cos(TURN) - dy * Math.sin(TURN), (PH / 2 + dx * Math.sin(TURN) + dy * Math.cos(TURN)) * SQUASH];
};
const coast = COAST.map(flat);
const mix = (a: Rgb, b: Rgb, t: number): Rgb => a.map((v, i) => v + (b[i] - v) * t);
const css = (c: Rgb, k: number): string => `rgb(${c.map((v) => Math.max(0, Math.min(255, v * k)) | 0).join(',')})`;
const noise = (a: number, b: number): number => {
  const n = Math.sin(a * 127.1 + b * 311.7) * 43758.5453;
  return n - Math.floor(n);
};

/** Whether a point is south of the shore, and how far it is from it. */
function shore(x: number, y: number): [boolean, number] {
  let distance = 1e9;
  let shoreY = 0;
  for (let i = 0; i < coast.length - 1; i += 1) {
    const [ax, ay] = coast[i];
    const [bx, by] = coast[i + 1];
    if (x >= ax && x < bx) shoreY = ay + ((by - ay) * (x - ax)) / (bx - ax);
    const vx = bx - ax;
    const vy = by - ay;
    const t = Math.max(0, Math.min(1, ((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)));
    distance = Math.min(distance, Math.hypot(x - ax - t * vx, y - ay - t * vy));
  }
  return [y > shoreY, distance];
}

let drawn: HTMLCanvasElement | null = null;
function terrain(): HTMLCanvasElement {
  if (drawn) return drawn;
  const canvas = document.createElement('canvas');
  canvas.width = PW * DETAIL;
  canvas.height = PH * SQUASH * DETAIL;
  const g = canvas.getContext('2d')!;
  g.scale(DETAIL, DETAIL);
  const R = 15;
  const w = R * Math.sqrt(3);
  const hw = w / 2;
  const a = R * SQUASH;
  const b = a / 2;
  const ca = Math.cos(-TURN);
  const sa = Math.sin(-TURN);
  const bump = (x: number, y: number, cx: number, cy: number, rx: number, ry: number): number =>
    Math.exp(-(((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2));
  for (let r = 0; r * R * 1.5 < PH + 80; r += 1) {
    for (let q = -1; q * w < PW + w; q += 1) {
      const px = q * w + (r % 2 ? hw : 0);
      const py = r * R * 1.5;
      const dx = px - PW / 2;
      const dy = py - PH / 2;
      const x = 1300 + dx * ca - dy * sa;
      const y = 400 + dx * sa + dy * ca;
      const [land, d] = shore(x, y);
      const n = noise(q, r);
      let h: number;
      let color: Rgb;
      if (land) {
        const jebel = bump(x, y, 1290, 235, 170, 75);
        const nafusa = bump(x, y, 330, 330, 200, 60);
        const qattara = bump(x, y, 1960, 690, 170, 90);
        const dune = (0.5 + 0.5 * Math.sin(x * 0.021 + y * 0.034 + Math.sin(x * 0.006) * 3)) ** 2 * Math.min(1, Math.max(0, (d - 90) / 260));
        h = Math.max(3, 6 + Math.min(1, d / 70) * 9 + jebel * 46 + nafusa * 30 + dune * 34 - qattara * 22 + n * 5);
        color = d < 16 ? [246, 205, 180] : mix([176, 110, 112], [255, 196, 164], Math.min(1, h / 62));
        // The Nile delta.
        if (x > 2200 && x < 2440 && d < 130) color = mix(color, [120, 150, 140], 0.7);
      } else {
        h = n * 2.4;
        color = mix(mix([92, 122, 176], [48, 58, 112], Math.min(1, d / 230)), [60, 70, 130], n * 0.25);
      }
      const X = px;
      const Y = py * SQUASH - h;
      if (land) {
        const D = h + 6;
        for (const [side, shade] of [[-1, css(color, 0.42)], [1, css(mix(color, [90, 60, 120], 0.35), 0.62)]] as const) {
          g.fillStyle = shade;
          g.beginPath();
          g.moveTo(X + side * hw, Y + b);
          g.lineTo(X, Y + a);
          g.lineTo(X, Y + a + D);
          g.lineTo(X + side * hw, Y + b + D);
          g.fill();
        }
      }
      g.beginPath();
      g.moveTo(X, Y - a);
      g.lineTo(X + hw, Y - b);
      g.lineTo(X + hw, Y + b);
      g.lineTo(X, Y + a);
      g.lineTo(X - hw, Y + b);
      g.lineTo(X - hw, Y - b);
      g.closePath();
      g.fillStyle = css(color, 0.94 + n * 0.1);
      g.fill();
      g.strokeStyle = land ? 'rgba(60,30,60,.28)' : 'rgba(20,18,50,.35)';
      g.lineWidth = 0.8;
      g.stroke();
    }
  }
  drawn = canvas;
  return canvas;
}

interface View {
  x: number;
  y: number;
  z: number;
  /** Where the focus sits in the canvas, as fractions. */
  sx: number;
  sy: number;
  lamp: number;
  step: number;
}

function viewFor(canvas: HTMLCanvasElement, step: number): View {
  const { clientWidth: W, clientHeight: H } = canvas;
  const narrow = W <= 820;
  const focus = [place(20.6, 31.6), place(20.15, 32.06), place(24, 32.02), place(23.4, 31.5)][step];
  const unit = narrow ? 0.62 : Math.max(1, W / 1440);
  const sy = narrow ? 0.56 : 0.5;
  const full = PH * SQUASH - 40;
  // Never zoom out past the drawn terrain.
  const z = Math.max([0.74, 1.45, 1.6, 0.74][step] * unit, (H * sy) / (focus[1] - 30), (H * (1 - sy)) / (full - focus[1]));
  return { x: focus[0], y: focus[1], z, sx: narrow ? 0.5 : [0.64, 0.71, 0.72, 0.7][step], sy, lamp: [430, 330, 360, 900][step] * unit, step };
}

function paint(canvas: HTMLCanvasElement, shade: HTMLCanvasElement, v: View, counters: string[]): void {
  const { clientWidth: W, clientHeight: H } = canvas;
  const g = canvas.getContext('2d');
  if (!W || !H || !g) return;
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  if (canvas.width !== Math.round(W * ratio) || canvas.height !== Math.round(H * ratio)) {
    canvas.width = Math.round(W * ratio);
    canvas.height = Math.round(H * ratio);
  }
  const ox = W * v.sx - v.x * v.z;
  const oy = H * v.sy - v.y * v.z;
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.fillStyle = '#111c30';
  g.fillRect(0, 0, W, H);
  g.imageSmoothingQuality = 'high';
  g.drawImage(terrain(), ox, oy, PW * v.z, PH * SQUASH * v.z);

  // Lamplight over the focus, multiplied onto the terrain at quarter size.
  shade.width = Math.ceil(W / 4);
  shade.height = Math.ceil(H / 4);
  const m = shade.getContext('2d')!;
  m.scale(0.25, 0.25);
  m.fillStyle = '#2c3a60';
  m.fillRect(0, 0, W, H);
  m.globalCompositeOperation = 'lighter';
  const light = m.createRadialGradient(W * v.sx, H * v.sy, 0, W * v.sx, H * v.sy, v.lamp);
  light.addColorStop(0, 'rgba(205,190,150,1)');
  light.addColorStop(0.45, 'rgba(205,190,150,.55)');
  light.addColorStop(1, 'rgba(205,190,150,0)');
  m.fillStyle = light;
  m.fillRect(0, 0, W, H);
  g.globalCompositeOperation = 'multiply';
  g.drawImage(shade, 0, 0, W, H);
  g.globalCompositeOperation = 'source-over';

  const points = TOWNS.map(([, lon, lat]): Point => {
    const [x, y] = place(lon, lat);
    return [ox + x * v.z, oy + (y - 14) * v.z];
  });
  const from = Math.floor(v.step);
  const reached = STOPS[from] + ((STOPS[from + 1] ?? 8) - STOPS[from]) * (v.step - from);
  const route = (to: number): void => {
    g.beginPath();
    g.moveTo(...points[0]);
    for (let i = 1; i < points.length && i <= Math.ceil(to); i += 1) {
      const k = Math.min(1, to - i + 1);
      const [ax, ay] = points[i - 1];
      const [bx, by] = points[i];
      g.lineTo(ax + (bx - ax) * k, ay + (by - ay) * k);
    }
    g.stroke();
  };
  g.lineJoin = 'round';
  g.lineCap = 'round';
  g.setLineDash([2, 8]);
  g.strokeStyle = 'rgba(255,241,236,.6)';
  g.lineWidth = 2;
  route(8);
  g.setLineDash([]);
  if (reached > 0) {
    g.strokeStyle = 'rgba(255,140,110,.35)';
    g.lineWidth = 11;
    route(reached);
    g.strokeStyle = '#fff1ea';
    g.lineWidth = 3.5;
    route(reached);
  }
  g.font = '700 16px Archivo, sans-serif';
  for (const i of STOPS) {
    const [x, y] = points[i];
    g.beginPath();
    g.arc(x, y, 6, 0, 7);
    g.fillStyle = i <= reached + 0.01 ? '#ffb199' : '#111c30';
    g.fill();
    g.strokeStyle = '#fff1ea';
    g.lineWidth = 2;
    g.stroke();
    g.lineWidth = 5;
    g.strokeStyle = 'rgba(17,28,48,.85)';
    g.strokeText(TOWNS[i][0], x + 12, y - 10);
    g.fillStyle = '#fff6f1';
    g.fillText(TOWNS[i][0], x + 12, y - 10);
  }

  // The players land at Tobruk.
  if (v.step <= 1.5) return;
  const landed = Math.min(1, (v.step - 1.5) * 2);
  const small = v.z < 0.9;
  const size = small ? 40 : 66;
  const [bx, by] = points[TOBRUK];
  g.globalAlpha = landed;
  // Phones have room for one row above the title.
  counters.slice(0, W <= 820 ? 3 : MOST_COUNTERS).forEach((mode, i) => {
    const x = bx - size / 2 + (i % 3) * (size + 12) - (small ? 0 : 30);
    const y = by + 34 + Math.floor(i / 3) * (size + 12) - (1 - landed) * 50;
    g.fillStyle = 'rgba(8,14,28,.45)';
    g.fillRect(x + 5, y + 9, size, size);
    g.fillStyle = '#2b3350';
    g.fillRect(x + 1, y + 5, size, size);
    g.fillStyle = PLAYER_FILLS[i % PLAYER_FILLS.length];
    g.fillRect(x, y, size, size);
    g.save();
    g.translate(x + size * 0.16, y + size * 0.26);
    g.scale((size * 0.68) / 54, (size * 0.68) / 54);
    g.strokeStyle = '#141d33';
    g.lineWidth = 3;
    g.lineCap = 'butt';
    g.strokeRect(2, 2, 50, 32);
    g.stroke(new Path2D(MEMORY[mode].glyph));
    g.restore();
  });
  g.globalAlpha = 1;
}

/** The coast behind the setup steps. The camera flies along it as they pass. */
export default function SetupMap({ step, counters }: { step: number; counters: string[] }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const shade = useRef<HTMLCanvasElement | null>(null);
  const view = useRef<View | null>(null);
  const flight = useRef(0);
  const now = useRef({ step, counters });
  now.current = { step, counters };

  const repaint = useRef(() => {
    if (!canvas.current || !view.current) return;
    shade.current ??= document.createElement('canvas');
    paint(canvas.current, shade.current, view.current, now.current.counters);
  }).current;

  useEffect(() => {
    const el = canvas.current;
    if (!el) return undefined;
    const observer = new ResizeObserver(() => {
      if (!flight.current) view.current = viewFor(el, now.current.step);
      repaint();
    });
    observer.observe(el);
    void document.fonts?.load('700 16px Archivo').then(repaint);
    return () => observer.disconnect();
  }, [repaint]);

  useEffect(() => {
    const el = canvas.current;
    const start = view.current && { ...view.current };
    if (!el || !start || start.step === step) return undefined;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      view.current = viewFor(el, step);
      repaint();
      return undefined;
    }
    const began = performance.now();
    const tick = (t: number): void => {
      const k = Math.min(1, Math.max(0, (t - began) / FLIGHT_MS));
      const eased = k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2;
      const end = viewFor(el, step);
      const next = { ...end };
      for (const key of Object.keys(end) as (keyof View)[]) next[key] = start[key] + (end[key] - start[key]) * eased;
      view.current = next;
      repaint();
      flight.current = k < 1 ? requestAnimationFrame(tick) : 0;
    };
    flight.current = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(flight.current);
      flight.current = 0;
    };
  }, [step, repaint]);

  const drawnCounters = counters.join();
  useEffect(() => {
    if (!flight.current) repaint();
  }, [drawnCounters, repaint]);

  return <canvas ref={canvas} className="setup-scene" role="img" aria-label="Relief map of the North African coast from Tripoli to Alexandria" />;
}
