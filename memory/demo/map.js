// A hex map for the replay: terrain from the scenario, counters from the event
// log, and short-lived marks for the things worth seeing (a refusal, an attack,
// a convoy arriving).

const SQRT3 = Math.sqrt(3);
// The theatre is 61 hexes wide and 178 tall; screens are the other way round. A
// quarter turn puts the coast across the frame instead of down a letterbox.
const ROT = Math.PI / 2;

const TERRAIN = {
  Sea: '#12293c',
  Coast: '#1b3c52',
  Clear: '#c8b189',
  Desert: '#d9c197',
  Rough: '#b09a76',
  Mountain: '#8d7c66',
  SaltMarsh: '#9fa98c',
  RockGravel: '#b7ab93',
  HeavyVegetation: '#8d9a63',
  Delta: '#93a168',
  Swamp: '#77855f',
  Escarpment: '#a5937a',
  Road: '#d9c9a6',
  Track: '#cbb894',
};

const SIDE = { Allied: '#5b8ff9', Axis: '#e08a4b' };

function axialToPixel(q, r, size) {
  return { x: size * 1.5 * r, y: -size * SQRT3 * (q + r / 2) };
}

export function createMap(canvas) {
  const ctx = canvas.getContext('2d');
  let scene = null;
  let cells = [];
  let objectives = new Map();
  let depots = new Map();
  let size = 12;
  let offset = { x: 0, y: 0 };
  let zoom = 1;
  let dpr = 1;

  function resize() {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    const { width, height } = canvas.getBoundingClientRect();
    canvas.width = Math.max(1, Math.floor(width * dpr));
    canvas.height = Math.max(1, Math.floor(height * dpr));
    terrain = null;
    draw();
  }

  function load(next) {
    scene = next;
    terrain = null;
    // The scenario ships the map as one entry per hex; keep the geometry and the
    // terrain code only, which is all the replay needs to draw.
    cells = (next.map.hexes ?? []).map((cell) => ({
      q: cell.hex.q,
      r: cell.hex.r,
      terrain: TERRAIN[cell.terrain] ?? '#6c7a86',
    }));
    objectives = new Map((next.objectives ?? []).map((o) => [`${o.hex.q},${o.hex.r}`, o]));
    depots = new Map((next.depots ?? []).map((d) => [`${d.hex.q},${d.hex.r}`, d]));
    fit();
  }

  function fit() {
    if (cells.length === 0) return;
    // Bounds in unit-size hex space, one pass, then a single scale factor: the
    // map is 2,000 hexes and the whole point is to see the theatre at once.
    const bounds = cells.reduce(
      (acc, c) => {
        const { x, y } = axialToPixel(c.q, c.r, 1);
        return {
          minX: Math.min(acc.minX, x),
          maxX: Math.max(acc.maxX, x),
          minY: Math.min(acc.minY, y),
          maxY: Math.max(acc.maxY, y),
        };
      },
      { minX: Infinity, maxX: -Infinity, minY: Infinity, maxY: -Infinity },
    );
    const { width, height } = canvas.getBoundingClientRect();
    const pad = 28;
    const spanX = Math.max(1, bounds.maxX - bounds.minX + SQRT3);
    const spanY = Math.max(1, bounds.maxY - bounds.minY + 2);
    size = Math.max(2.5, Math.min((width - pad * 2) / spanX, (height - pad * 2) / spanY));
    zoom = 1;
    offset = {
      x: width / 2 - (size * (bounds.minX + bounds.maxX)) / 2,
      y: height / 2 - (size * (bounds.minY + bounds.maxY)) / 2,
    };
    terrain = null;
    draw();
  }

  // ---- interaction: wheel zooms about the cursor, drag pans ----
  let dragging = null;
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    const before = { x: (mx - offset.x) / zoom, y: (my - offset.y) / zoom };
    zoom = Math.min(8, Math.max(0.35, zoom * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
    offset = { x: mx - before.x * zoom, y: my - before.y * zoom };
    terrain = null;
    draw();
  }, { passive: false });
  canvas.addEventListener('pointerdown', (e) => {
    dragging = { x: e.clientX, y: e.clientY, ox: offset.x, oy: offset.y };
    canvas.setPointerCapture(e.pointerId);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    offset = { x: dragging.ox + (e.clientX - dragging.x), y: dragging.oy + (e.clientY - dragging.y) };
    terrain = null;
    draw();
  });
  canvas.addEventListener('pointerup', () => { dragging = null; });
  window.addEventListener('resize', resize);
  // The canvas has a 300x150 default bitmap until told otherwise, so an initial
  // resize is not optional: without it the map draws into a postage stamp in the
  // corner of a 1020px viewport.
  requestAnimationFrame(() => {
    resize();
    if (cells.length > 0) fit();
  });

  // ---- drawing ----
  function hexPath(context, cx, cy, radius) {
    context.beginPath();
    for (let i = 0; i < 6; i += 1) {
      const angle = (Math.PI / 180) * (60 * i - 30) + ROT;
      const x = cx + radius * Math.cos(angle);
      const y = cy + radius * Math.sin(angle);
      if (i === 0) context.moveTo(x, y);
      else context.lineTo(x, y);
    }
    context.closePath();
  }

  function project(q, r) {
    const { x, y } = axialToPixel(q, r, size);
    return { x: x * zoom + offset.x, y: y * zoom + offset.y };
  }

  let state = { units: [], marks: [], clock: 0 };
  let terrain = null;

  /** The terrain and its sites only change when the camera does. */
  function paintTerrain(width, height) {
    const layer = document.createElement('canvas');
    layer.width = canvas.width;
    layer.height = canvas.height;
    const tctx = layer.getContext('2d');
    tctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    tctx.fillStyle = '#0a0d10';
    tctx.fillRect(0, 0, width, height);
    const radius = size * zoom;
    for (const cell of cells) {
      const { x, y } = project(cell.q, cell.r);
      if (x < -radius * 2 || y < -radius * 2 || x > width + radius * 2 || y > height + radius * 2) continue;
      hexPath(tctx, x, y, radius * 0.98);
      tctx.fillStyle = cell.terrain;
      tctx.fill();
    }
    if (radius > 6) {
      tctx.strokeStyle = 'rgba(0,0,0,0.18)';
      tctx.lineWidth = 0.6;
      for (const cell of cells) {
        const { x, y } = project(cell.q, cell.r);
        if (x < -radius * 2 || y < -radius * 2 || x > width + radius * 2 || y > height + radius * 2) continue;
        hexPath(tctx, x, y, radius * 0.98);
        tctx.stroke();
      }
    }
    for (const [, depot] of depots) {
      const { x, y } = project(depot.hex.q, depot.hex.r);
      const s = Math.max(4, radius * 0.42);
      tctx.fillStyle = 'rgba(232, 211, 154, 0.9)';
      tctx.fillRect(x - s / 2, y - s / 2, s, s);
    }
    for (const [, objective] of objectives) {
      const { x, y } = project(objective.hex.q, objective.hex.r);
      tctx.beginPath();
      tctx.arc(x, y, Math.max(4, radius * 0.56), 0, Math.PI * 2);
      tctx.strokeStyle = 'rgba(232, 211, 154, 0.75)';
      tctx.lineWidth = Math.max(1, radius * 0.12);
      tctx.stroke();
    }
    return layer;
  }

  function draw() {
    const { width, height } = canvas.getBoundingClientRect();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = '#0a0d10';
    ctx.fillRect(0, 0, width, height);
    if (cells.length === 0) return;

    const radius = size * zoom;
    if (!terrain) terrain = paintTerrain(width, height);
    ctx.drawImage(terrain, 0, 0, width, height);

    // Snapshots of the playhead: refusals flash, attacks spark, arrivals pulse.
    for (const mark of state.marks) {
      const age = state.clock - mark.born;
      if (age > mark.life) continue;
      const alpha = 1 - age / mark.life;
      const { x, y } = project(mark.hex.q, mark.hex.r);
      // At the theatre zoom a hex is three pixels wide, so a mark scales with a
      // floor: the refusal is the thing the eye should catch.
      const unit = Math.max(radius, 9);
      const r = unit * (0.5 + 1.4 * (age / mark.life));
      ctx.save();
      ctx.globalAlpha = Math.max(0, alpha);
      if (mark.kind === 'refusal') {
        ctx.fillStyle = 'rgba(217, 80, 63, 0.25)';
        ctx.beginPath();
        ctx.arc(x, y, Math.max(7, unit * 0.9), 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = '#ff7260';
        ctx.lineWidth = Math.max(1.6, unit * 0.2);
        const d = unit * 0.5;
        ctx.beginPath();
        ctx.moveTo(x - d, y - d); ctx.lineTo(x + d, y + d);
        ctx.moveTo(x + d, y - d); ctx.lineTo(x - d, y + d);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.stroke();
      } else {
        ctx.strokeStyle = mark.kind === 'attack' ? '#f2d16b' : '#9ad0b4';
        ctx.lineWidth = Math.max(1.3, unit * 0.16);
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.restore();
    }

    // Counters. A moving unit is drawn between its hexes, so a replay reads as
    // movement rather than as teleportation. At the theatre zoom the hexes are
    // three pixels wide and the counters are the only thing that must stay
    // legible, so they keep a floor size with a soft halo.
    const dot = Math.max(5, radius * 0.5);
    for (const unit of state.units) {
      if (!unit.hex) continue;
      let { x, y } = project(unit.hex.q, unit.hex.r);
      if (unit.anim) {
        const t = Math.min(1, (state.clock - unit.anim.started) / unit.anim.duration);
        if (t < 1) {
          const from = project(unit.anim.from.q, unit.anim.from.r);
          const to = project(unit.anim.to.q, unit.anim.to.r);
          const ease = t < 0.5 ? 2 * t * t : 1 - 2 * (1 - t) * (1 - t);
          x = from.x + (to.x - from.x) * ease;
          y = from.y + (to.y - from.y) * ease;
        } else {
          delete unit.anim;
        }
      }
      const color = SIDE[unit.side] ?? '#8899aa';
      ctx.beginPath();
      ctx.arc(x, y, dot * 1.9, 0, Math.PI * 2);
      ctx.fillStyle = `${color}33`;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(x, y, dot, 0, Math.PI * 2);
      ctx.fillStyle = color;
      ctx.fill();
      ctx.lineWidth = Math.max(1, dot * 0.22);
      ctx.strokeStyle = 'rgba(8, 11, 14, 0.85)';
      ctx.stroke();
      if (radius > 9) {
        ctx.fillStyle = '#0a0d10';
        ctx.font = `${Math.max(7, dot * 0.95)}px ui-monospace, Menlo, monospace`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(String(unit.strength ?? ''), x, y + 0.5);
      }
    }
  }

  /** Frame a set of hexes — used to follow the action instead of the whole map. */
  function frame(hexes) {
    if (!hexes || hexes.length === 0) return;
    const { width, height } = canvas.getBoundingClientRect();
    const pts = hexes.map((h) => axialToPixel(h.q, h.r, 1));
    // Trim the outliers: one unit detached from the front would otherwise set
    // the bounds and the camera would frame the empty desert between them.
    const trim = (values, fraction) => {
      const sorted = [...values].sort((a, b) => a - b);
      const skip = Math.floor(sorted.length * fraction);
      return [sorted[Math.min(skip, sorted.length - 1)], sorted[Math.max(0, sorted.length - 1 - skip)]];
    };
    const [minX, maxX] = trim(pts.map((p) => p.x), 0.15);
    const [minY, maxY] = trim(pts.map((p) => p.y), 0.15);
    const pad = 120;
    // A span floor as well as a ceiling: the front can be a handful of units in
    // one corner, and framing those alone fills the screen with three hexes and
    // no idea where they are. 38 hexes across is close enough to read a counter
    // and far enough to see the coast it is on.
    const spanX = Math.max(38, maxX - minX + 2);
    const spanY = Math.max(26, maxY - minY + 2);
    // 20,406 hexes: fitting the theatre makes every counter a pixel, so the
    // camera holds a readable hex size and frames the stretch of front where
    // the last events happened instead.
    size = Math.min(12, Math.max(7, Math.min((width - pad) / spanX, (height - pad) / spanY)));
    zoom = 1;
    offset = {
      x: width / 2 - (size * (minX + maxX)) / 2,
      y: height / 2 - (size * (minY + maxY)) / 2,
    };
    terrain = null;
    draw();
  }

  return {
    load,
    fit,
    frame,
    resize,
    render(next) {
      state = { ...next, clock: (next.clock ?? performance.now()) };
      draw();
    },
    get size() { return size * zoom; },
    debug: () => ({ size, zoom, offset, cells: cells.length, marks: state.marks.length, units: state.units.length }),
  };
}
