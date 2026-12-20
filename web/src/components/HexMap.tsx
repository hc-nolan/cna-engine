import { useEffect, useMemo, useRef, useState } from 'react';
import type { DepotView, GameMap, Hex, Unit } from '../types';
import { hexPath, hexToPixel, mapBounds } from '../layout';

const TERRAIN_COLOR: Record<string, string> = {
  Sea: 'var(--sea)',
  Clear: 'var(--village)',
  Desert: 'var(--sand)',
  Rough: '#9a7a4e',
  Mountain: '#6a4a30',
  SaltMarsh: '#7a9a8a',
  RockGravel: '#9a9282',
  HeavyVegetation: '#3f6a34',
  Delta: '#2f5f5a',
  Swamp: '#5a6a3a',
  Escarpment: 'var(--escarp)',
  Road: 'var(--road)',
  Track: '#a08a58',
  Coast: 'var(--coast)',
  Oasis: 'var(--oasis)',
  Village: 'var(--village)',
  MajorCity: '#b0a080',
};

/** What a unit was last ordered to do: a destination, drawn as an intent. */
export interface GoalMarker {
  unit: number;
  from: Hex;
  to: Hex;
  label: string;
  /** Weeks this order has stood unchanged; 1 is "given this week". */
  weeksUnchanged: number;
  refused: boolean;
  side: 'Allied' | 'Axis';
  /** The player's own note from a declared `plan`, when there is one. */
  note?: string | null;
  /** A plan the player declared, not a destination inferred from an order. */
  declared: boolean;
}

interface Props {
  map: GameMap;
  units: Unit[];
  depots: DepotView[];
  objectives: Hex[];
  selectedId: number | null;
  onSelect: (unit: Unit | null) => void;
  focusHex: { q: number; r: number } | null;
  goals?: GoalMarker[];
}

export default function HexMap({ map, units, depots, objectives, selectedId, onSelect, focusHex, goals = [] }: Props) {
  const size = 20;
  const pad = 26;
  const full = mapBounds(map.hexes.map((h) => h.hex), size);
  const totalW = full.width + pad * 2;
  const totalH = full.height + pad * 2;
  const MINIMAP_W = 220;
  const minimapH = (MINIMAP_W * totalH) / totalW;
  const minimapScale = MINIMAP_W / totalW;

  // Terrain is static; bake all hexes into one path per terrain type so the
  // map is 17 SVG nodes instead of ~20k and never re-renders on events.
  const terrainPaths = useMemo(() => {
    const main = new Map<string, string>();
    const mini = new Map<string, string>();
    for (const h of map.hexes) {
      const { x, y } = hexToPixel(h.hex.q, h.hex.r, size);
      main.set(h.terrain, (main.get(h.terrain) ?? '') + hexPath(x, y, size));
      const mx = (x - full.minX) * minimapScale;
      const my = (y - full.minY) * minimapScale;
      mini.set(h.terrain, (mini.get(h.terrain) ?? '') + hexPath(mx, my, size * minimapScale));
    }
    return { main, mini };
  }, [map, size, full.minX, full.minY, minimapScale]);

  // Open on the action, not on the theatre: the full map is ~20k hexes, so a
  // fit-to-window view makes every counter and every order sub-pixel. The reset
  // button still offers the whole map.
  const [zoom, setZoom] = useState(10);
  const [center, setCenter] = useState({ x: full.minX + full.width / 2, y: full.minY + full.height / 2 });
  const [follow, setFollow] = useState(true);
  const svgRef = useRef<SVGSVGElement>(null);
  const dragRef = useRef<{ sx: number; sy: number; cx: number; cy: number } | null>(null);

  // What the camera follows: the middle of the units on the board. A single unit
  // event can be a rear-area supply check, and following that leaves the front
  // off screen; the front is where both sides are.
  const actionFocus = useMemo(() => {
    const live = units.filter((u) => u.hex);
    if (live.length === 0) return focusHex ? hexToPixel(focusHex.q, focusHex.r, size) : null;
    let x = 0;
    let y = 0;
    for (const unit of live) {
      const at = hexToPixel(unit.hex!.q, unit.hex!.r, size);
      x += at.x;
      y += at.y;
    }
    return { x: x / live.length, y: y / live.length };
  }, [units, focusHex, size]);

  useEffect(() => {
    if (!follow || !actionFocus) return;
    setCenter(actionFocus);
  }, [actionFocus, follow]);

  const winW = totalW / zoom;
  const winH = totalH / zoom;
  const viewBox = `${center.x - winW / 2} ${center.y - winH / 2} ${winW} ${winH}`;

  // The cap is above the opening zoom, or `+` from the default view would zoom
  // *out* and the viewing distance could never be recovered.
  const applyZoom = (factor: number) => setZoom((z) => Math.min(16, Math.max(1, z * factor)));

  const onWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    applyZoom(e.deltaY < 0 ? 1.2 : 1 / 1.2);
  };

  const scale = svgRef.current ? winW / svgRef.current.clientWidth : 1;

  return (
    <div className="map-container" onDragStart={(e) => e.preventDefault()}>
      <svg
        ref={svgRef}
        viewBox={viewBox}
        preserveAspectRatio="xMidYMid meet"
        onDragStart={(e) => e.preventDefault()}
        onWheel={onWheel}
        onMouseDown={(e) => {
          // Without this, dragging the board starts the browser's native
          // selection/drag, which paints a translucent copy of the SVG over the
          // map as if the image were being dragged.
          if (e.button !== 0) return;
          e.preventDefault();
          dragRef.current = { sx: e.clientX, sy: e.clientY, cx: center.x, cy: center.y };
          onSelect(null);
        }}
        onMouseMove={(e) => {
          if (!dragRef.current) return;
          const dx = (e.clientX - dragRef.current.sx) * scale;
          const dy = (e.clientY - dragRef.current.sy) * scale;
          if (dx !== 0 || dy !== 0) {
            // A hand pan means the viewer wants to look elsewhere; keeping
            // follow on would snap the camera back to the action on the next
            // event after Play resumes.
            setFollow(false);
          }
          setCenter({ x: dragRef.current.cx - dx, y: dragRef.current.cy - dy });
        }}
        onMouseUp={() => (dragRef.current = null)}
        onMouseLeave={() => (dragRef.current = null)}
        style={{ cursor: dragRef.current ? 'grabbing' : 'grab' }}
      >
        {[...terrainPaths.main.entries()].map(([terrain, d]) => (
          <path
            key={terrain}
            d={d}
            fill={TERRAIN_COLOR[terrain] ?? 'var(--sand)'}
            stroke="var(--border)"
            strokeWidth={0.7}
          />
        ))}

        {/* Objectives */}
        {objectives.map((o) => {
          const { x, y } = hexToPixel(o.q, o.r, size);
          const name = map.hexes.find((h) => h.hex.q === o.q && h.hex.r === o.r)?.name ?? null;
          return (
            <g key={`obj-${o.q},${o.r}`}>
              <rect x={x - 5} y={y - 5} width={10} height={10} fill="var(--accent)" transform={`rotate(45 ${x} ${y})`} />
              <title>{name ?? 'objective'}</title>
              {name && (
                <text x={x} y={y - 12} textAnchor="middle" fontSize={8} fill="var(--accent)" fontFamily="monospace">
                  {name}
                </text>
              )}
            </g>
          );
        })}

        {/* Depots */}
        {depots.map((d) => {
          const { x, y } = hexToPixel(d.hex.q, d.hex.r, size);
          const color = d.side === 'Allied' ? 'var(--allied)' : 'var(--axis)';
          return (
            <g key={`depot-${d.hex.q},${d.hex.r}`}>
              <circle cx={x} cy={y} r={6} fill={color} stroke="var(--panel)" strokeWidth={1.5} />
              <title>{d.name} (depot, {d.side})</title>
              <text x={x} y={y + 18} textAnchor="middle" fontSize={7.5} fill="var(--muted)" fontFamily="monospace">
                {d.name}
              </text>
            </g>
          );
        })}

        {/* Unit counters — CSS-transformed so moves animate between hexes */}
        {units
          .filter((u) => u.hex)
          .map((u) => {
            const { x, y } = hexToPixel(u.hex!.q, u.hex!.r, size);
            const color = u.side === 'Allied' ? 'var(--allied)' : 'var(--axis)';
            const selected = u.id === selectedId;
            return (
              <g
                key={u.id}
                className={`unit${selected ? ' unit-selected' : ''}`}
                style={{
                  transform: `translate(${x}px, ${y}px)`,
                  transition: 'transform 600ms cubic-bezier(0.35, 0, 0.2, 1)',
                  cursor: 'pointer',
                }}
                onClick={(e) => {
                  e.stopPropagation();
                  onSelect(u);
                }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  e.preventDefault();
                }}
              >
                <circle
                  cx={0}
                  cy={0}
                  r={11}
                  fill="var(--panel-2)"
                  stroke={u.supply === 'OutOfSupply' ? 'var(--error)' : color}
                  strokeWidth={selected ? 3 : 2}
                />
                <text x={0} y={4} textAnchor="middle" fontSize={11} fontWeight="bold" fill="var(--text)" fontFamily="monospace">
                  {u.strength}
                </text>
                {(u.water === 0 || (u.fuel === 0 && u.fuel_capacity > 0) || u.contact) && (
                  <g>
                    {u.water === 0 && <circle cx={-4} cy={-8} r={2.5} fill="#4a8ad0" />}
                    {u.fuel === 0 && u.fuel_capacity > 0 && <circle cx={4} cy={-8} r={2.5} fill="var(--warning)" />}
                    {u.contact && <circle cx={0} cy={-8} r={2.5} fill="var(--error)" />}
                  </g>
                )}
                <title>{`${u.name} (${u.side} ${u.nationality}, ${u.kind}, ${u.supply})`}</title>
              </g>
            );
          })}
        {/* Orders, as intent rather than as the log: a dashed line to the hex the
            unit was last sent to, a diamond there, and the place's name. Drawn
            last so it sits over counters it starts from. */}
        {goals.map((goal, index) => {
          // A dozen orders crossing the map with a label each is a wall of text.
          // Names appear when they can be read; the tooltip has the rest.
          const showLabel = goals.length <= 8;
          const from = hexToPixel(goal.from.q, goal.from.r, size);
          const to = hexToPixel(goal.to.q, goal.to.r, size);
          const color = goal.side === 'Allied' ? 'var(--allied)' : 'var(--axis)';
          const ink = goal.refused ? 'var(--error)' : color;
          // Two goals on one hex would print their labels on top of each other.
          const stack = goals
            .slice(0, index)
            .filter((other) => other.to.q === goal.to.q && other.to.r === goal.to.r).length;
          const labelY = to.y - 18 - stack * 11;
          const note = goal.note?.trim();
          const shown = note ? (note.length > 44 ? `${note.slice(0, 43)}…` : note) : goal.label;
          const text = `${shown}${goal.weeksUnchanged > 1 ? ` · w${goal.weeksUnchanged}` : ''}`;
          return (
            <g key={`goal-${goal.unit}`} className="goal">
              <line
                x1={from.x}
                y1={from.y}
                x2={to.x}
                y2={to.y}
                stroke={ink}
                strokeWidth={1.2}
                strokeDasharray={goal.refused ? '2 4' : '5 4'}
                opacity={0.65}
                strokeLinecap="round"
              />
              <rect
                x={to.x - 4.5}
                y={to.y - 4.5}
                width={9}
                height={9}
                fill={goal.declared ? ink : 'none'}
                stroke={ink}
                strokeWidth={1.6}
                transform={`rotate(45 ${to.x} ${to.y})`}
              />
              {showLabel && (
                <text x={to.x + 9} y={labelY} fontSize={10} fill={ink} fontFamily="monospace">
                  {text}
                </text>
              )}
              <title>
                {`${goal.side} unit ${goal.unit} ${goal.declared ? 'planned' : 'ordered'} to ${goal.label}`}
                {note ? ` — ${note}` : ''}
                {goal.refused ? ' — refused' : ''}
                {goal.weeksUnchanged > 1 ? `, unchanged for ${goal.weeksUnchanged} weeks` : ''}
              </title>
            </g>
          );
        })}
      </svg>

      <svg
        className="minimap"
        width={MINIMAP_W}
        height={minimapH}
        viewBox={`0 0 ${MINIMAP_W} ${minimapH}`}
        style={{ width: MINIMAP_W, height: minimapH }}
        onClick={(e) => {
          const rect = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
          setCenter({
            x: ((e.clientX - rect.left) / rect.width) * totalW + full.minX,
            y: ((e.clientY - rect.top) / rect.height) * totalH + full.minY,
          });
          setFollow(false);
        }}
      >
        <rect x={0} y={0} width={MINIMAP_W} height={minimapH} fill="var(--sea)" />
        {[...terrainPaths.mini.entries()].map(([terrain, d]) => (
          <path
            key={`mm-${terrain}`}
            d={d}
            fill={TERRAIN_COLOR[terrain] ?? 'var(--sand)'}
            stroke="none"
          />
        ))}
        <rect
          x={(center.x - winW / 2 - full.minX) * minimapScale}
          y={(center.y - winH / 2 - full.minY) * minimapScale}
          width={winW * minimapScale}
          height={winH * minimapScale}
          fill="none"
          stroke="var(--accent)"
          strokeWidth={1.5}
        />
      </svg>

      <div className="map-controls">
        <button
          onClick={() => setFollow((f) => !f)}
          style={follow ? { borderColor: 'var(--accent)', color: 'var(--accent)' } : {}}
          title={follow ? 'Following action (click to stop)' : 'Follow action'}
        >
          ◎
        </button>
        <button onClick={() => applyZoom(1.35)} title="Zoom in">＋</button>
        <button onClick={() => applyZoom(1 / 1.35)} title="Zoom out">－</button>
        <button
          onClick={() => {
            setZoom(1);
            setCenter({ x: full.minX + full.width / 2, y: full.minY + full.height / 2 });
          }}
          title="Reset view"
        >
          ⟳
        </button>
      </div>
    </div>
  );
}
