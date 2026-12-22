// The leaderboard's sea: every player is an island as high as their rating is
// above 1500, or a hole as deep as it is below.
import { MEMORY, MEMORY_MODES, START_RATING } from './league.ts';
import type { Standing } from './league.ts';

const S3 = Math.sqrt(3);
const SQUASH = 0.66;
/** Neighbours of a flat-top hex, clockwise from north. */
const AROUND = [[0, -1], [1, -1], [1, 0], [0, 1], [-1, 1], [-1, 0]];
const FLOWER = [...AROUND, [0, 0]];
const MOST = 8;

type Rgb = number[];
const noise = (a: number, b: number): number => {
  const n = Math.sin(a * 127.1 + b * 311.7) * 43758.5453;
  return n - Math.floor(n);
};
const css = (c: Rgb, k: number): string => `rgb(${c.map((v) => Math.max(0, Math.min(255, v * k)) | 0).join(',')})`;
const mix = (a: Rgb, b: Rgb, t: number): Rgb => a.map((v, i) => v + (b[i] - v) * t);

interface Isle {
  player: Standing;
  column: number;
  row: number;
  label: string;
}
interface Layout {
  isles: Isle[];
  rows: number;
  /** Row titles, when each row is one model and each column one kind of memory. */
  models: string[] | null;
}

/** Two models crossed with memory make a neat grid. Anything else goes in rank order. */
export function arrange(players: Standing[]): Layout {
  const models = [...new Set(players.map((p) => p.model))];
  const cells = new Set(players.map((p) => `${p.model}|${p.memory}`));
  if (models.length === 2 && !models.includes(null) && cells.size === players.length && players.length > 4) {
    const isles = players.map((player) => ({
      player,
      column: MEMORY_MODES.indexOf(player.memory),
      row: models.indexOf(player.model),
      label: MEMORY[player.memory].label,
    }));
    return { isles, rows: 2, models: models as string[] };
  }
  const shown = players.slice(0, MOST);
  const isles = shown.map((player, i) => ({ player, column: i % 4, row: Math.floor(i / 4), label: player.name }));
  return { isles, rows: Math.ceil(shown.length / 4), models: null };
}

export class IslesView {
  selected: string | null = null;
  private canvas: HTMLCanvasElement;
  private hits: { name: string; x: number; y: number; w: number; h: number }[] = [];

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
  }

  pick(x: number, y: number): string | null {
    for (let i = this.hits.length - 1; i >= 0; i -= 1) {
      const h = this.hits[i];
      if (x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h) return h.name;
    }
    return null;
  }

  draw(players: Standing[]): void {
    const { clientWidth: W, clientHeight: H } = this.canvas;
    const g = this.canvas.getContext('2d');
    if (!W || !H || !g) return;
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    if (this.canvas.width !== Math.round(W * ratio) || this.canvas.height !== Math.round(H * ratio)) {
      this.canvas.width = Math.round(W * ratio);
      this.canvas.height = Math.round(H * ratio);
    }
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    g.fillStyle = '#111c30';
    g.fillRect(0, 0, W, H);

    const narrow = W < 820;
    const s = narrow ? W / 33 : Math.max(17, Math.min(34, (W * 0.66) / 35));
    const ox = narrow ? W * 0.5 : W * 0.65;
    const oy = narrow ? H * 0.56 : H * 0.53;
    const half = s / 2;
    const hh = (S3 / 2) * SQUASH * s;
    const X = (q: number): number => ox + 1.5 * q * s;
    const Y = (q: number, r: number): number => oy + S3 * (r + q / 2) * SQUASH * s;

    const layout = arrange(players);
    const wide = Math.min(4, Math.max(1, ...layout.isles.map((i) => i.column + 1)));
    const owner = new Map<string, Standing>();
    const isles = layout.isles.map((isle) => {
      const q = Math.round(isle.column * 6 - (wide - 1) * 3);
      const rowOffset = layout.rows < 2 ? 0 : (isle.row ? 1 : -1) * (narrow ? 5 : 3);
      const r = Math.round(rowOffset - q / 2);
      for (const [x, y] of FLOWER) owner.set(`${q + x},${r + y}`, isle.player);
      return { ...isle, q, r };
    });
    const placeOf = new Map(isles.map((i) => [i.player, i]));

    // Tall leads are scaled down so that the highest island stays in the picture.
    const widest = Math.max(1, ...players.map((p) => Math.abs(p.rating - START_RATING)));
    const perPoint = Math.min((0.72 * s) / 28, (s * 4.6) / widest);
    const lift = (p: Standing): number => (p.rating - START_RATING) * perPoint;

    const outline = (x: number, y: number): void => {
      g.moveTo(x - s, y);
      g.lineTo(x - half, y - hh);
      g.lineTo(x + half, y - hh);
      g.lineTo(x + s, y);
      g.lineTo(x + half, y + hh);
      g.lineTo(x - half, y + hh);
      g.closePath();
    };
    const hex = (x: number, y: number): void => {
      g.beginPath();
      outline(x, y);
    };
    const shape = (color: string, points: number[][]): void => {
      g.fillStyle = color;
      g.beginPath();
      points.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
      g.fill();
    };

    const cells: [number, number, number, number][] = [];
    const columns = Math.ceil(W / s);
    const depth = 2 * (Math.ceil(H / s) + 4);
    for (let q = -columns; q <= columns; q += 1) {
      for (let r = -depth; r <= depth; r += 1) {
        const x = X(q);
        const y = Y(q, r);
        if (x >= -s && x <= W + s && y >= -hh && y <= H + hh) cells.push([q, r, x, y]);
      }
    }
    cells.sort((a, b) => a[3] - b[3]);
    g.lineWidth = 1;
    for (const [q, r, x, seaY] of cells) {
      const p = owner.get(`${q},${r}`);
      const n = noise(q + 50, r + 90);
      if (!p) {
        let near = 9;
        for (const i of isles) {
          const dq = q - i.q;
          const dr = r - i.r;
          near = Math.min(near, (Math.abs(dq) + Math.abs(dr) + Math.abs(dq + dr)) / 2);
        }
        const far = Math.max(0, Math.min(1, (near - 2) / 6));
        hex(x, seaY);
        g.fillStyle = css(mix([78, 114, 172], [40, 62, 108], far ** 0.7), 0.95 + n * 0.1);
        g.fill();
        g.strokeStyle = 'rgba(10,18,44,.32)';
        g.stroke();
        continue;
      }
      const above = p.rating >= START_RATING;
      const on = this.selected === p.name;
      if (above) {
        const h = lift(p) + n * s * 0.16;
        const side = h + 2;
        const y = seaY - h;
        const color = on ? [255, 196, 172] : mix([206, 136, 128], [240, 180, 156], Math.min(1, h / (110 * perPoint)));
        shape(css(color, 0.4), [[x - s, y], [x - half, y + hh], [x + half, y + hh], [x + s, y], [x + s, y + side], [x + half, y + hh + side], [x - half, y + hh + side], [x - s, y + side]]);
        shape(css(color, 0.62), [[x + half, y + hh], [x + s, y], [x + s, y + side], [x + half, y + hh + side]]);
        hex(x, y);
        g.fillStyle = css(color, 0.93 + n * 0.1);
        g.fill();
        g.strokeStyle = 'rgba(50,24,44,.3)';
        g.stroke();
      } else {
        const deep = -lift(p);
        const isle = placeOf.get(p)!;
        g.save();
        g.beginPath();
        for (const [dq, dr] of FLOWER) outline(X(isle.q + dq), Y(isle.q + dq, isle.r + dr));
        g.clip();
        hex(x, seaY + deep);
        g.fillStyle = on ? '#b98f8d' : css([104, 98, 128], 0.92 + n * 0.12);
        g.fill();
        g.strokeStyle = 'rgba(10,18,44,.4)';
        g.stroke();
        const wall = (toward: number, x1: number, y1: number, x2: number, y2: number, color: string): void => {
          const [dq, dr] = AROUND[toward];
          if (owner.get(`${q + dq},${r + dr}`) !== p) shape(color, [[x1, y1], [x2, y2], [x2, y2 + deep], [x1, y1 + deep]]);
        };
        wall(0, x - half, seaY - hh, x + half, seaY - hh, '#22375f');
        wall(1, x + half, seaY - hh, x + s, seaY, '#1b2d51');
        wall(5, x - s, seaY, x - half, seaY - hh, '#2b4474');
        g.restore();
      }
    }

    // The sea fades into the page.
    const fade = (x: number, y: number, stops: [number, number][]): void => {
      const gradient = g.createLinearGradient(0, 0, x, y);
      for (const [at, alpha] of stops) gradient.addColorStop(at, `rgba(17,28,48,${alpha})`);
      g.fillStyle = gradient;
      g.fillRect(0, 0, W, H);
    };
    if (!narrow) fade(W, 0, [[0, 1], [0.24, 0.9], [0.36, 0], [0.95, 0], [1, 0.5]]);
    fade(0, H, [[0, 1], [0.2, 0], [0.84, 0], [1, 1]]);

    const text = (value: string, x: number, y: number, limit?: number): void => {
      let shown = value;
      while (limit && shown.length > 4 && g.measureText(shown).width > limit) shown = `${shown.slice(0, -2).trimEnd()}…`;
      g.lineWidth = 5;
      g.strokeStyle = 'rgba(17,28,48,.9)';
      g.strokeText(shown, x, y);
      g.fillStyle = '#fff';
      g.fillText(shown, x, y);
    };
    this.hits = [];
    const cw = Math.max(26, s * 1.55);
    const ch = cw * 0.76;
    const ratingSize = narrow ? 14 : Math.max(16, Math.min(21, s * 0.74));
    const labelSize = narrow ? 12 : 16;
    g.lineJoin = 'round';
    g.textAlign = 'center';
    for (const { player: p, q, r } of isles) {
      const x = X(q);
      const t = Y(q, r) - lift(p) - (p.rating >= START_RATING ? s * 0.08 : 0) - ch * 0.7;
      g.fillStyle = 'rgba(6,10,24,.45)';
      g.fillRect(x - cw / 2 + 3, t + 5, cw, ch);
      g.fillStyle = '#8f9bb0';
      g.fillRect(x - cw / 2, t + 3, cw, ch);
      g.fillStyle = '#eef2f8';
      g.fillRect(x - cw / 2, t, cw, ch);
      g.save();
      const w = cw * 0.66;
      g.translate(x - w / 2, t + (ch - (w * 36) / 54) / 2);
      g.scale(w / 54, w / 54);
      g.strokeStyle = '#141d33';
      g.lineWidth = 3.2;
      g.strokeRect(2, 2, 50, 32);
      g.stroke(new Path2D(MEMORY[p.memory].glyph));
      g.restore();
      g.font = `800 ${ratingSize}px Archivo, sans-serif`;
      text(String(Math.round(p.rating)), x, t - 8);
      this.hits.push({ name: p.name, x: x - s * 2.4, y: t - 26, w: s * 4.8, h: Math.max(ch + 26, Y(q, r) + hh * 3 - t + 26) });
    }

    g.font = `650 ${labelSize}px Archivo, sans-serif`;
    for (const isle of isles) {
      // In the grid each column is named once, under its lowest island.
      if (layout.models && isles.some((i) => i.column === isle.column && i.row > isle.row)) continue;
      const label = layout.models && narrow && isle.player.memory === 'both' ? 'Both' : isle.label;
      text(label, X(isle.q), Y(isle.q, isle.r) + hh * 3 + labelSize * 1.6, s * 8.4);
    }
    layout.models?.forEach((model, row) => {
      const first = isles.filter((i) => i.row === row).sort((a, b) => a.column - b.column)[0];
      if (!first) return;
      g.textAlign = narrow ? 'left' : 'right';
      if (narrow) text(model, 10, Y(first.q, first.r) + hh * 3 + labelSize * (row ? 3.2 : 1.8));
      else text(model, X(first.q) - s * 3, Y(first.q, first.r) + 5);
    });
  }
}
