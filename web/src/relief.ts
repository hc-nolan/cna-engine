// The relief map: the campaign board drawn as raised hexes on a canvas, with
// counters, moves, attacks and place names on top.
import type { GameMap, Hex, Side, Terrain } from './types';
import { TILT, worldX, worldY } from './campaign.ts';
import type { Campaign, FrameUnit } from './campaign.ts';

export const SIDE_COLOR: Record<Side, string> = { Allied: '#f0dfb2', Axis: '#8fa4f4' };

/** Unit symbols in a 54 by 36 box, matching the ones on the counters. */
export const UNIT_GLYPH: Record<string, string> = {
  Armor: 'M12 18a15 8 0 1 0 30 0a15 8 0 1 0 -30 0',
  Artillery: 'M24 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0',
  Infantry: 'M2 2L52 34M52 2L2 34',
  Motorized: 'M2 2L52 34M52 2L2 34M27 2V34',
};

type Rgb = [number, number, number];

const LAND: Partial<Record<Terrain, { color: Rgb; height: number }>> = {
  Clear: { color: [222, 156, 142], height: 0.45 },
  Desert: { color: [240, 186, 156], height: 0.6 },
  Rough: { color: [172, 108, 112], height: 1.15 },
  Mountain: { color: [134, 82, 102], height: 2.3 },
  SaltMarsh: { color: [214, 196, 190], height: 0.2 },
  RockGravel: { color: [176, 140, 136], height: 0.85 },
  Delta: { color: [112, 152, 140], height: 0.3 },
  Swamp: { color: [88, 128, 132], height: 0.12 },
  HeavyVegetation: { color: [134, 152, 112], height: 0.6 },
};

const ROOT3 = Math.sqrt(3);
const NEIGHBOURS = [[1, 0], [1, -1], [0, -1], [-1, 0], [-1, 1], [0, 1]];
/** How far the sea is carried past the printed board. */
const SEA_MARGIN = 26;

const noise = (a: number, b: number): number => {
  const n = Math.sin(a * 127.1 + b * 311.7) * 43758.5453;
  return n - Math.floor(n);
};
const shade = (c: Rgb, k: number): string =>
  `rgb(${c.map((v) => Math.max(0, Math.min(255, v * k)) | 0).join(',')})`;
const cellKey = (q: number, r: number): number => (q + 500) * 4096 + r + 1000;

interface Cell {
  x: number;
  y: number;
  h: number;
  land: boolean;
  top: string;
  side: string;
  lit: string;
}

export interface Relief {
  cells: Cell[];
  heights: Map<number, number>;
  /** The printed board's extent in map units; its southern edge is `bottom`. */
  bounds: { left: number; right: number; top: number; bottom: number };
}

const reliefs = new WeakMap<GameMap, Relief>();

export function reliefOf(map: GameMap): Relief {
  const known = reliefs.get(map);
  if (known) return known;
  const grid = new Map<number, { q: number; r: number; terrain: Terrain; d?: number }>();
  const bounds = { left: Infinity, right: -Infinity, top: Infinity, bottom: -Infinity };
  for (const { hex, terrain } of map.hexes) {
    grid.set(cellKey(hex.q, hex.r), { q: hex.q, r: hex.r, terrain });
    bounds.left = Math.min(bounds.left, worldX(hex));
    bounds.right = Math.max(bounds.right, worldX(hex));
    bounds.top = Math.min(bounds.top, worldY(hex));
    bounds.bottom = Math.max(bounds.bottom, worldY(hex));
  }
  let edge = [...grid.values()].filter((c) => c.terrain !== 'Sea');
  for (const c of edge) c.d = 0;
  while (edge.length) {
    const next: typeof edge = [];
    for (const c of edge) {
      for (const [dq, dr] of NEIGHBOURS) {
        const q = c.q + dq;
        const r = c.r + dr;
        let n = grid.get(cellKey(q, r));
        if (!n && c.d! < SEA_MARGIN && worldY({ q, r }) <= bounds.bottom) {
          n = { q, r, terrain: 'Sea' };
          grid.set(cellKey(q, r), n);
        }
        if (n && n.d === undefined) {
          n.d = c.d! + 1;
          next.push(n);
        }
      }
    }
    edge = next;
  }
  const heights = new Map<number, number>();
  const cells: Cell[] = [];
  for (const c of grid.values()) {
    const n = noise(c.q, c.r);
    const x = worldX(c);
    const y = worldY(c);
    let color: Rgb;
    let h = 0;
    if (c.terrain === 'Sea') {
      const depth = Math.pow(Math.min(1, ((c.d ?? 30) - 1) / SEA_MARGIN), 0.6);
      const k = 0.96 + n * 0.08;
      color = [(86 - 48 * depth) * k, (122 - 62 * depth) * k, (176 - 76 * depth) * k];
    } else {
      const land = LAND[c.terrain] ?? LAND.Clear!;
      const k = 0.93 + n * 0.11;
      color = [land.color[0] * k, land.color[1] * k, land.color[2] * k];
      const flat = y / TILT;
      const dunes = c.terrain === 'Desert' ? 1.1 : c.terrain === 'Clear' ? 0.45 : 0;
      h = land.height + n * 0.2
        + dunes * Math.pow(0.5 + 0.5 * Math.sin(x * 0.22 + flat * 0.38 + Math.sin(x * 0.07) * 2.6), 2);
    }
    heights.set(cellKey(c.q, c.r), h);
    cells.push({ x, y, h, land: c.terrain !== 'Sea', top: shade(color, 1), side: shade(color, 0.42), lit: shade(color, 0.62) });
  }
  cells.sort((a, b) => a.y - b.y);
  const relief = { cells, heights, bounds };
  reliefs.set(map, relief);
  return relief;
}

type Point = [number, number];
interface Placed {
  unit: FrameUnit;
  p: Point;
  alpha: number;
}

/** Names still worth showing when the whole map is in view. */
const FAR_NAMES = new Set(['Benghazi', 'Tobruk', 'Alexandria', 'El Agheila', 'Sidi Barrani', 'Siwa']);

export class MapView {
  x = 0;
  y = 0;
  z = 23;
  cx = 0.5;
  cy = 0.46;
  /** The week shown; a fraction puts the counters part-way to the next one. */
  week = 0;
  selected: number | null = null;
  labels = true;
  private canvas: HTMLCanvasElement;
  private terrain: HTMLCanvasElement | null = null;
  private terrainKey = '';
  private light: HTMLCanvasElement | null = null;
  private hits: { id: number; x: number; y: number; w: number; h: number }[] = [];

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
  }

  toWorld(px: number, py: number): Point {
    const { clientWidth: W, clientHeight: H } = this.canvas;
    return [(px - W * this.cx) / this.z + this.x, (py - H * this.cy) / this.z + this.y];
  }

  /** Zooms while keeping the point under the cursor where it is. */
  zoomAt(px: number, py: number, z: number): void {
    const [wx, wy] = this.toWorld(px, py);
    this.z = z;
    const [nx, ny] = this.toWorld(px, py);
    this.x += wx - nx;
    this.y += wy - ny;
  }

  pick(px: number, py: number): number | null {
    for (let i = this.hits.length - 1; i >= 0; i -= 1) {
      const h = this.hits[i];
      if (px >= h.x - 3 && px <= h.x + h.w + 3 && py >= h.y - 3 && py <= h.y + h.h + 5) return h.id;
    }
    return null;
  }

  draw(campaign: Campaign): void {
    const map = campaign.scene.map;
    const { clientWidth: W, clientHeight: H } = this.canvas;
    if (!map || !W || !H) return;
    const relief = reliefOf(map);
    const dp = Math.min(2, window.devicePixelRatio || 1);
    const pw = Math.round(W * dp);
    const ph = Math.round(H * dp);
    if (this.canvas.width !== pw || this.canvas.height !== ph) {
      this.canvas.width = pw;
      this.canvas.height = ph;
    }
    const g = this.canvas.getContext('2d')!;
    const { z } = this;
    const ox = W * this.cx - this.x * z;
    const oy = H * this.cy - this.y * z;

    // The ground only changes when the camera moves, so it is kept between frames.
    this.terrain ??= document.createElement('canvas');
    const viewKey = [pw, ph, ox, oy, z, relief.cells.length].join();
    if (viewKey !== this.terrainKey) {
      this.terrainKey = viewKey;
      if (this.terrain.width !== pw || this.terrain.height !== ph) {
        this.terrain.width = pw;
        this.terrain.height = ph;
      }
      const t = this.terrain.getContext('2d')!;
      t.setTransform(dp, 0, 0, dp, 0, 0);
      drawGround(t, relief, W, H, ox, oy, z);
    }
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.drawImage(this.terrain, 0, 0);
    g.setTransform(dp, 0, 0, dp, 0, 0);

    const last = campaign.frames.length - 1;
    const w0 = Math.max(0, Math.min(last, Math.floor(this.week)));
    const now = campaign.frames[w0];
    const next = campaign.frames[Math.min(last, w0 + 1)];
    const t = Math.max(0, Math.min(1, this.week - w0));
    const ease = t * t * (3 - 2 * t);
    const cw = Math.max(15, Math.min(46, z * 1.42));
    const ch = cw * 0.8;

    const at = (hex: Hex): Point => {
      const lift = (relief.heights.get(cellKey(hex.q, hex.r)) ?? 0) * 0.55;
      return [ox + worldX(hex) * z, oy + (worldY(hex) - lift) * z];
    };
    // Units sharing a hex are fanned out like a stack of counters.
    const stand = (units: FrameUnit[]): Map<number, Point> => {
      const stacks = new Map<number, number>();
      const points = new Map<number, Point>();
      for (const unit of units) {
        const k = cellKey(unit.hex.q, unit.hex.r);
        const depth = stacks.get(k) ?? 0;
        stacks.set(k, depth + 1);
        const [x, y] = at(unit.hex);
        points.set(unit.id, [x + depth * cw * 0.3, y - depth * ch * 0.3]);
      }
      return points;
    };
    const from = stand(now.units);
    const to = stand(next.units);
    const placed: Placed[] = now.units.map((unit) => {
      const p = from.get(unit.id)!;
      const q = to.get(unit.id);
      if (!q) return { unit, p, alpha: 1 - t };
      return { unit, p: [p[0] + (q[0] - p[0]) * ease, p[1] + (q[1] - p[1]) * ease], alpha: 1 };
    });

    this.drawLight(g, placed, W, H);

    for (const place of campaign.places) {
      const [x, y] = at(place.hex);
      if (x < -90 || x > W + 90 || y < -20 || y > H + 20) continue;
      if (place.objective) {
        const i = campaign.scene.objectives.findIndex((o) => o.q === place.hex.q && o.r === place.hex.r);
        const owner = now.owners[i];
        g.beginPath();
        g.ellipse(x, y, z * 0.86, z * 0.86 * TILT, 0, 0, 7);
        g.lineWidth = Math.max(2, z * 0.13);
        g.strokeStyle = '#111c30';
        g.stroke();
        g.lineWidth = Math.max(1.5, z * 0.1);
        g.strokeStyle = owner ? SIDE_COLOR[owner] : '#fff';
        g.stroke();
      } else {
        const k = Math.max(4, z * 0.5);
        g.fillStyle = '#fff';
        g.fillRect(x - k * 0.35, y - k * 0.35, k * 0.7, k * 0.7);
      }
    }

    const byId = new Map(placed.map((p) => [p.unit.id, p]));
    if (z > 9) {
      for (const trail of now.trails) {
        const end = byId.get(trail.unit)?.p;
        const line = trail.path.slice(0, -1).map(at);
        line.push(end ?? at(trail.path[trail.path.length - 1]));
        g.lineCap = 'round';
        g.lineJoin = 'round';
        g.beginPath();
        line.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
        g.strokeStyle = 'rgba(17,28,48,.7)';
        g.lineWidth = z * 0.26 + 3;
        g.stroke();
        g.strokeStyle = SIDE_COLOR[trail.side];
        g.lineWidth = z * 0.26;
        g.stroke();
      }
    }
    for (const strike of now.strikes) {
      drawStrike(g, byId.get(strike.attacker)?.p ?? at(strike.from), byId.get(strike.defender)?.p ?? at(strike.to), cw, z);
    }

    this.hits = [];
    placed.sort((a, b) => a.p[1] - b.p[1]);
    // A selected unit is lifted to the top of its stack.
    const chosen = placed.findIndex((p) => p.unit.id === this.selected);
    if (chosen >= 0) placed.push(...placed.splice(chosen, 1));
    for (const { unit, p, alpha } of placed) {
      const x = p[0] - cw / 2;
      const y = p[1] - ch * 0.62;
      if (x < -cw || x > W || y < -ch || y > H) continue;
      this.hits.push({ id: unit.id, x, y, w: cw, h: ch });
      g.globalAlpha = alpha;
      drawCounter(g, unit, x, y, cw, ch, this.selected === unit.id);
      g.globalAlpha = 1;
    }

    if (this.labels) this.drawNames(g, campaign, at, W, H, ch);
  }

  /** Dims the map away from the units, so the eye goes to where they can see. */
  private drawLight(g: CanvasRenderingContext2D, placed: Placed[], W: number, H: number): void {
    this.light ??= document.createElement('canvas');
    const scale = 0.25;
    this.light.width = Math.ceil(W * scale);
    this.light.height = Math.ceil(H * scale);
    const m = this.light.getContext('2d')!;
    m.scale(scale, scale);
    m.fillStyle = '#737d98';
    m.fillRect(0, 0, W, H);
    m.globalCompositeOperation = 'lighter';
    const radius = Math.max(70, this.z * 9);
    for (const { p: [x, y] } of placed) {
      if (x < -radius || x > W + radius || y < -radius || y > H + radius) continue;
      const lamp = m.createRadialGradient(x, y, 0, x, y, radius);
      lamp.addColorStop(0, 'rgba(118,96,70,.75)');
      lamp.addColorStop(1, 'rgba(110,92,56,0)');
      m.fillStyle = lamp;
      m.fillRect(x - radius, y - radius, radius * 2, radius * 2);
    }
    g.globalCompositeOperation = 'multiply';
    g.drawImage(this.light, 0, 0, W, H);
    g.globalCompositeOperation = 'source-over';
  }

  private drawNames(
    g: CanvasRenderingContext2D,
    campaign: Campaign,
    at: (hex: Hex) => Point,
    W: number,
    H: number,
    ch: number,
  ): void {
    const { z } = this;
    const size = z > 16 ? 15 : 13;
    g.font = `650 ${size}px Archivo, sans-serif`;
    g.lineJoin = 'round';
    const taken = this.hits.map((h) => ({ ...h }));
    for (const place of campaign.places) {
      if (z < 9 && !FAR_NAMES.has(place.name)) continue;
      const [x, y] = at(place.hex);
      if (x < -60 || x > W + 60 || y < 0 || y > H + 40) continue;
      const width = g.measureText(place.name).width;
      const lx = x - width / 2;
      let ly = y - (z > 9 ? ch * 0.75 : 10);
      const blocked = (): boolean =>
        taken.some((h) => h.x < lx + width + 4 && h.x + h.w > lx - 4 && h.y < ly + 4 && h.y + h.h > ly - size);
      for (let k = 0; k < 6 && blocked(); k += 1) ly -= size + 3;
      taken.push({ id: -1, x: lx, y: ly - size, w: width, h: size });
      g.lineWidth = 5;
      g.strokeStyle = 'rgba(17,28,48,.88)';
      g.strokeText(place.name, lx, ly);
      g.fillStyle = '#fff';
      g.fillText(place.name, lx, ly);
    }
  }
}

function drawGround(
  g: CanvasRenderingContext2D,
  relief: Relief,
  W: number,
  H: number,
  ox: number,
  oy: number,
  z: number,
): void {
  g.fillStyle = 'rgb(38,60,100)';
  g.fillRect(0, 0, W, H);
  const southEdge = oy + relief.bounds.bottom * z;
  g.fillStyle = '#22324f';
  if (southEdge < H) g.fillRect(0, southEdge, W, H - southEdge);
  const b = z / 2;
  const hh = (ROOT3 / 2) * TILT * z;
  const fine = z > 9;
  g.lineWidth = fine ? 1 : 0.5;
  for (const c of relief.cells) {
    const x = ox + c.x * z;
    const y = oy + c.y * z - c.h * z * 0.55;
    if (x < -z || x > W + z || y < -hh * 2 - z || y > H + hh + z * 2) continue;
    if (c.land) {
      const drop = (c.h + 0.35) * z * 0.55;
      g.fillStyle = c.side;
      g.beginPath();
      g.moveTo(x - z, y);
      g.lineTo(x - b, y + hh);
      g.lineTo(x + b, y + hh);
      g.lineTo(x + z, y);
      g.lineTo(x + z, y + drop);
      g.lineTo(x + b, y + hh + drop);
      g.lineTo(x - b, y + hh + drop);
      g.lineTo(x - z, y + drop);
      g.fill();
      if (fine) {
        g.fillStyle = c.lit;
        g.beginPath();
        g.moveTo(x + b, y + hh);
        g.lineTo(x + z, y);
        g.lineTo(x + z, y + drop);
        g.lineTo(x + b, y + hh + drop);
        g.fill();
      }
    }
    g.beginPath();
    g.moveTo(x - z, y);
    g.lineTo(x - b, y - hh);
    g.lineTo(x + b, y - hh);
    g.lineTo(x + z, y);
    g.lineTo(x + b, y + hh);
    g.lineTo(x - b, y + hh);
    g.closePath();
    g.fillStyle = c.top;
    g.fill();
    g.strokeStyle = c.land ? 'rgba(40,24,48,.26)' : 'rgba(12,20,50,.3)';
    g.stroke();
  }
}

/** A white arrow with a dark outline, stopping short of the defender. */
function drawStrike(g: CanvasRenderingContext2D, from: Point, to: Point, cw: number, z: number): void {
  const angle = Math.atan2(to[1] - from[1], to[0] - from[0]);
  const length = Math.hypot(to[0] - from[0], to[1] - from[1]);
  // Adjacent hexes leave little room, so the arrow gives way before it vanishes.
  const gap = Math.min(cw * 0.72, length * 0.35);
  if (length < 6) return;
  const tip: Point = [to[0] - Math.cos(angle) * gap, to[1] - Math.sin(angle) * gap];
  const head = Math.max(8, z * 0.55);
  for (const [color, outline] of [['#111c30', 5], ['#ffffff', 0]] as const) {
    g.strokeStyle = color;
    g.fillStyle = color;
    g.lineWidth = Math.max(3, z * 0.17) + outline;
    g.lineJoin = 'round';
    g.beginPath();
    g.moveTo(...from);
    g.lineTo(tip[0] - Math.cos(angle) * head * 0.8, tip[1] - Math.sin(angle) * head * 0.8);
    g.stroke();
    g.beginPath();
    g.moveTo(...tip);
    g.lineTo(tip[0] - Math.cos(angle - 0.5) * head, tip[1] - Math.sin(angle - 0.5) * head);
    g.lineTo(tip[0] - Math.cos(angle + 0.5) * head, tip[1] - Math.sin(angle + 0.5) * head);
    g.closePath();
    g.fill();
    if (outline) {
      g.lineWidth = outline;
      g.stroke();
    }
  }
}

function drawCounter(
  g: CanvasRenderingContext2D,
  unit: FrameUnit,
  x: number,
  y: number,
  cw: number,
  ch: number,
  selected: boolean,
): void {
  const edge = Math.max(2, cw * 0.09);
  g.fillStyle = 'rgba(6,10,24,.5)';
  g.fillRect(x + edge, y + edge * 1.8, cw, ch);
  g.fillStyle = '#2b3350';
  g.fillRect(x, y + edge, cw, ch);
  g.fillStyle = SIDE_COLOR[unit.side];
  g.fillRect(x, y, cw, ch);
  if (selected) {
    g.strokeStyle = '#fff';
    g.lineWidth = 3;
    g.strokeRect(x - 2.5, y - 2.5, cw + 5, ch + edge + 5);
  }
  if (unit.cutSince != null) {
    g.strokeStyle = '#111c30';
    g.lineWidth = 2;
    g.setLineDash([4, 3]);
    g.strokeRect(x + 1.5, y + 1.5, cw - 3, ch - 3);
    g.setLineDash([]);
  }
  const small = cw < 24;
  const sw = cw * (small ? 0.72 : 0.54);
  const sh = sw * 0.62;
  g.strokeStyle = '#141d33';
  g.fillStyle = '#141d33';
  g.lineCap = 'butt';
  g.lineWidth = Math.max(1.2, cw * 0.045);
  drawSymbol(g, unit.kind, x + (cw - sw) / 2, y + (small ? (ch - sh) / 2 : ch * 0.1), sw, sh);
  if (!small) {
    g.font = `800 ${Math.round(cw * 0.36)}px Archivo, sans-serif`;
    g.textAlign = 'center';
    g.fillText(String(unit.strength), x + cw / 2, y + ch * 0.92);
    g.textAlign = 'left';
  }
}

export function drawSymbol(g: CanvasRenderingContext2D, kind: string, x: number, y: number, w: number, h: number): void {
  g.strokeRect(x, y, w, h);
  g.beginPath();
  if (kind === 'Armor') {
    g.ellipse(x + w / 2, y + h / 2, w * 0.33, h * 0.27, 0, 0, 7);
    g.stroke();
  } else if (kind === 'Artillery') {
    g.arc(x + w / 2, y + h / 2, h * 0.2, 0, 7);
    g.fill();
  } else {
    g.moveTo(x, y);
    g.lineTo(x + w, y + h);
    g.moveTo(x + w, y);
    g.lineTo(x, y + h);
    if (kind === 'Motorized') {
      g.moveTo(x + w / 2, y);
      g.lineTo(x + w / 2, y + h);
    }
    g.stroke();
  }
}
