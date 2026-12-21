/**
 * The inspector: one page, no build step, no dependency. It asks the HTTP API for
 * a player's graph and draws it, so a human (or a judge) can see what the agent
 * knows — and click a node to read the transcript it came from.
 *
 * Kept inline because the whole point is that `node src/server.ts` is enough.
 */
export function inspectorHtml(players: string[]): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Engram — memory inspector</title>
<style>
  :root { --bg:#0f1115; --panel:#161a21; --fg:#e6e9ef; --muted:#8b94a5; --line:#2a3040;
          --fact:#6ea8fe; --procedure:#7ee2a8; --doctrine:#f2c14e; --episode:#c792ea;
          --entity:#8b94a5; --session:#ff9aa2; --player:#e6e9ef; }
  * { box-sizing: border-box; }
  body { margin:0; background:var(--bg); color:var(--fg); font:13px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace; }
  header { display:flex; gap:16px; align-items:baseline; padding:12px 16px; border-bottom:1px solid var(--line); }
  #demo { margin-left:auto; color:var(--fg); text-decoration:underline; text-underline-offset:3px; }
  #demo:hover { color:var(--memory,#9ad0b4); }
  h1 { font-size:14px; letter-spacing:.12em; text-transform:uppercase; margin:0; }
  select, button { background:var(--panel); color:var(--fg); border:1px solid var(--line); padding:4px 8px; font:inherit; }
  #wrap { display:grid; grid-template-columns:1fr 360px; height:calc(100vh - 49px); }
  svg { width:100%; height:100%; display:block; cursor:grab; }
  aside { border-left:1px solid var(--line); padding:12px; overflow:auto; background:var(--panel); }
  .muted { color:var(--muted); }
  .tag { display:inline-block; padding:1px 6px; border:1px solid var(--line); border-radius:999px; font-size:11px; }
  .node text { font-size:9px; fill:var(--muted); pointer-events:none; }
  .edge { stroke:var(--line); stroke-width:1; }
  .edge.supersedes { stroke:var(--doctrine); stroke-dasharray:3 3; opacity:.8; }
  .edge.from { stroke:#33405a; stroke-dasharray:2 4; opacity:.55; }
  .node.closed circle { opacity:.28; }
  .node.closed text { opacity:.45; text-decoration:line-through; }
  .node.closed { filter:saturate(.4); }
  #legend { display:flex; gap:10px; flex-wrap:wrap; }
  #legend span { display:flex; gap:4px; align-items:center; }
  #legend i { width:8px; height:8px; border-radius:50%; display:inline-block; }
  pre { white-space:pre-wrap; word-break:break-word; }
</style>
</head>
<body>
<header style="flex-wrap:wrap;gap:10px">
  <h1>Engram</h1>
  <span class="muted">memory inspector</span>
  <select id="player">${players.map((p) => `<option>${escapeHtml(p)}</option>`).join('')}</select>
  <button id="reload">reload</button>
  <button id="fit" title="fit every node on screen">fit</button>
  <label id="turns-label"><input type="checkbox" id="turns" /> show turns</label>
  <a id="demo" href="/demo/" title="A real game replayed, with this brain's recall beside it" style="white-space:nowrap">Watch a game</a>
  <span id="count" class="muted" style="white-space:nowrap"></span>
  <span id="legend">
    <span><i style="background:var(--doctrine)"></i>supersedes</span>
    <span><i style="background:var(--fact)"></i>fact</span>
    <span><i style="background:var(--procedure)"></i>procedure</span>
    <span><i style="background:var(--doctrine)"></i>doctrine</span>
    <span><i style="background:var(--episode)"></i>episode</span>
    <span><i style="background:var(--entity)"></i>entity</span>
    <span><i style="background:var(--session)"></i>session</span>
  </span>
</header>
<div id="wrap">
  <svg id="canvas"><g id="camera"></g></svg>
  <aside><div id="detail" class="muted">Click a node. Everything here came from a session; the citation is the event sequence you can read.</div></aside>
</div>
<script>
const COLORS = { Fact:'--fact', Procedure:'--procedure', Doctrine:'--doctrine', Episode:'--episode', Entity:'--entity', Session:'--session', Player:'--player' };
const svg = document.getElementById('canvas');
const camera = document.getElementById('camera');
const detail = document.getElementById('detail');
const playerSelect = document.getElementById('player');
let nodes = [], edges = [], view = { x: 0, y: 0, k: 1 }, drag = null;

function colour(label) { return getComputedStyle(document.documentElement).getPropertyValue(COLORS[label] || '--muted').trim() || '#888'; }

async function load() {
  const player = playerSelect.value;
  // What the brain worked out, plus the game and the turn it came from. The
  // episodic layer is a checkbox away, because 900 turns of bookkeeping drawn at
  // the same weight as four facts is a transcript, not a picture of a memory.
  const focus = document.getElementById('turns').checked ? 'all' : 'knowledge';
  const res = await fetch('/v1/' + encodeURIComponent(player) + '/graph?limit=250&focus=' + focus);
  const data = await res.json();
  nodes = data.nodes.map((n, i) => ({ ...n, x: Math.cos(i * 2.399) * 120 + (Math.random() - .5) * 40,
                                      y: Math.sin(i * 2.399) * 120 + (Math.random() - .5) * 40, vx: 0, vy: 0 }));
  const byId = new Map(nodes.map((n) => [n.id, n]));
  edges = data.edges.filter((e) => byId.has(e.source) && byId.has(e.target));
  const derived = nodes.filter((n) => n.label === 'Fact' || n.label === 'Procedure' || n.label === 'Doctrine').length;
  document.getElementById('count').textContent =
    derived + ' worked out · ' + nodes.length + ' nodes · ' + edges.length + ' edges';
  // Let the springs settle, then put everything on screen - and again while they
  // are still spreading, because a view fitted at 700ms is stale by 2s.
  for (const delay of [300, 1200, 2800]) setTimeout(fitView, delay);
  render();
}

function render() {
  const ns = 'http://www.w3.org/2000/svg';
  camera.replaceChildren();
  const edgeLayer = document.createElementNS(ns, 'g');
  for (const e of edges) {
    const line = document.createElementNS(ns, 'line');
    line.setAttribute('class', 'edge' + (e.type === 'SUPERSEDES' ? ' supersedes' : e.type === 'FROM' ? ' from' : ''));
    camera.appendChild(line);
    e.el = line;
  }
  for (const n of nodes) {
    const g = document.createElementNS(ns, 'g');
    g.setAttribute('class', 'node');
    if (n.closed) g.setAttribute('class', 'node closed');
    const circle = document.createElementNS(ns, 'circle');
    circle.setAttribute('r', n.label === 'Fact' || n.label === 'Procedure' ? 6 : 4);
    circle.setAttribute('fill', colour(n.label));
    circle.setAttribute('opacity', n.label === 'Episode' ? .45 : .95);
    const label = document.createElementNS(ns, 'text');
    label.textContent = (n.text || n.id).slice(0, 34);
    label.setAttribute('dx', 8);
    label.setAttribute('dy', 3);
    // A transparent disc, so a 4px dot is not a 4px target.
    const hit = document.createElementNS(ns, 'circle');
    hit.setAttribute('r', 11);
    hit.setAttribute('fill', 'transparent');
    g.append(hit, circle, label);
    // A click is a pointerdown and a pointerup in the same place. Attaching
    // a click listener on the node does not work here: the simulation moves every
    // node each frame, so the element under the cursor at pointerup is often the
    // background, and the browser never fires a click at all. Track the gesture
    // instead - a press that did not move selects, one that moved drags.
    g.addEventListener('pointerdown', (ev) => {
      ev.stopPropagation();
      drag = { node: n, ...toWorld(ev), moved: false, at: performance.now() };
    });
    camera.appendChild(g);
    n.el = g;
  }
  tick();
}

function toWorld(ev) {
  const rect = svg.getBoundingClientRect();
  return { x: (ev.clientX - rect.left - rect.width / 2) / view.k + view.x,
           y: (ev.clientY - rect.top - rect.height / 2) / view.k + view.y };
}

let frame = 0;
function tick() {
  // A small spring/repulsion simulation: enough to keep structure legible.
  for (let i = 0; i < 2; i += 1) {
    for (const a of nodes) {
      for (const b of nodes) {
        if (a === b) continue;
        const dx = a.x - b.x, dy = a.y - b.y;
        // 12px apart is a pile of overlapping labels, so the close-range push is
        // much stronger than the inverse-square one that shapes the rest.
        const d2 = Math.max(36, dx * dx + dy * dy);
        const f = 2400 / d2;
        const push = (dx / Math.sqrt(d2)) * Math.min(2.5, 40 / Math.sqrt(d2)) + dx * f;
        const pushY = (dy / Math.sqrt(d2)) * Math.min(2.5, 40 / Math.sqrt(d2)) + dy * f;
        a.vx += push * 0.05; a.vy += pushY * 0.05;
      }
      a.vx -= a.x * 0.0016; a.vy -= a.y * 0.0016;
    }
    for (const e of edges) {
      const a = nodes.find((n) => n.id === e.source), b = nodes.find((n) => n.id === e.target);
      if (!a || !b) continue;
      const dx = b.x - a.x, dy = b.y - a.y;
      const d = Math.max(1, Math.hypot(dx, dy));
      const f = (d - 70) * 0.01;
      a.vx += (dx / d) * f; a.vy += (dy / d) * f;
      b.vx -= (dx / d) * f; b.vy -= (dy / d) * f;
    }
    for (const n of nodes) {
      if (drag && drag.node === n) { n.x = drag.x; n.y = drag.y; n.vx = 0; n.vy = 0; continue; }
      // A weak pull toward the middle. Repulsion alone pushes a 250-node store
      // thousands of pixels out, and a graph nobody can see is not a graph.
      n.vx -= n.x * 0.0012; n.vy -= n.y * 0.0012;
      n.vx *= 0.85; n.vy *= 0.85;
      n.x += n.vx; n.y += n.vy;
      // A soft fence. Repulsion alone spreads twenty nodes over three screens, and
      // fitting that on screen makes every label two pixels tall.
      const radius = Math.hypot(n.x, n.y);
      if (radius > 380) { n.x *= 380 / radius; n.y *= 380 / radius; }
    }
  }
  const rect = svg.getBoundingClientRect();
  camera.setAttribute('transform', 'translate(' + (rect.width / 2 + view.x * view.k) + ',' + (rect.height / 2 + view.y * view.k) + ') scale(' + view.k + ')');
  for (const e of edges) {
    const a = nodes.find((n) => n.id === e.source), b = nodes.find((n) => n.id === e.target);
    if (!a || !b) continue;
    e.el.setAttribute('x1', a.x); e.el.setAttribute('y1', a.y);
    e.el.setAttribute('x2', b.x); e.el.setAttribute('y2', b.y);
  }
  for (const n of nodes) n.el.setAttribute('transform', 'translate(' + n.x + ',' + n.y + ')');
  frame = requestAnimationFrame(tick);
}

function fitView() {
  if (nodes.length === 0) return;
  const rect = svg.getBoundingClientRect();
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const n of nodes) {
    minX = Math.min(minX, n.x); maxX = Math.max(maxX, n.x);
    minY = Math.min(minY, n.y); maxY = Math.max(maxY, n.y);
  }
  const spanX = Math.max(80, maxX - minX + 80);
  const spanY = Math.max(80, maxY - minY + 80);
  view.k = Math.min(1.4, Math.max(0.55, Math.min(rect.width / spanX, rect.height / spanY)));
  view.x = -(minX + maxX) / 2;
  view.y = -(minY + maxY) / 2;
}

async function show(node) {
  const player = playerSelect.value;
  const res = await fetch('/v1/' + encodeURIComponent(player) + '/node?id=' + encodeURIComponent(node.id));
  const data = await res.json();
  const citations = (data.events || []).map((ev) => '#' + ev.seq + ' [' + ev.kind + '] ' + ev.text).join('\\n');
  const status = data.closed ? '<span class="tag" style="margin-left:6px;border-color:var(--doctrine)">superseded</span>' : '';
  detail.innerHTML = '<div><span class="tag" style="border-color:' + colour(node.label) + '">' + escapeHtml(node.label) + '</span>' + status + '</div>' +
    '<h3>' + escapeHtml(node.text || node.id) + '</h3>' +
    '<p class="muted">' + escapeHtml(node.id) + '</p>' +
    (citations ? '<h4>source events</h4><pre>' + escapeHtml(citations) + '</pre>' : '<p class="muted">no linked events</p>');
}

function escapeHtml(text) { return String(text).replace(/[&<>"]/g, (c) => ({ '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;' }[c])); }

// camera controls
svg.addEventListener('pointerdown', (ev) => { drag = { pan: true, x: ev.clientX - view.x * view.k, y: ev.clientY - view.y * view.k }; });
svg.addEventListener('pointermove', (ev) => {
  if (!drag) return;
  if (drag.node) {
    const p = toWorld(ev);
    if (Math.hypot(p.x - drag.x, p.y - drag.y) > 3) drag.moved = true;
    drag.x = p.x;
    drag.y = p.y;
  }
  else if (drag.pan) { view.x = (ev.clientX - drag.x) / view.k; view.y = (ev.clientY - drag.y) / view.k; }
});
svg.addEventListener('pointerup', () => {
  // Select on a press that stayed put: the node is the thing the reader aimed at,
  // even if the simulation has since moved it a pixel.
  if (drag?.node && !drag.moved && performance.now() - drag.at < 800) show(drag.node);
  drag = null;
});
svg.addEventListener('wheel', (ev) => { ev.preventDefault(); view.k = Math.min(4, Math.max(0.2, view.k * (ev.deltaY < 0 ? 1.1 : 0.9))); }, { passive: false });

document.getElementById('reload').addEventListener('click', load);
document.getElementById('fit').addEventListener('click', fitView);
document.getElementById('turns').addEventListener('change', load);
playerSelect.addEventListener('change', load);
load();
</script>
</body>
</html>`;
}

function escapeHtml(text: string): string {
  return text.replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[character] ?? character);
}
