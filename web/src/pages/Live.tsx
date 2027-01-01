import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { PointerEvent } from 'react';
import type { SeatUsage, Side, ThoughtPart, Unit } from '../types';
import { describeStock } from '../types.ts';
import { SIDES, describeTruckOrder, heldArea, markedPoints, weekOrders, weekStory, weekUpkeep, whereabouts, worldX, worldY } from '../campaign.ts';
import type { Campaign, FrameUnit } from '../campaign.ts';
import { messageOf, sendJson, useLiveGame, useReplay } from '../data.ts';
import type { GameSource } from '../data.ts';
import { MapView, SIDE_COLOR, UNIT_GLYPH, reliefOf } from '../relief.ts';
import { describePlan, readOrders, readProse } from '../plan.ts';
import type { OrderKind } from '../plan.ts';
import { link } from '../route.ts';
import { costText, shortCount, timeText, tokenText } from '../usage.ts';
import { Notice } from '../Shell';

const WEEK_MS = 700;
const HOLD_MS = 450;
const EVENT_HOLD_MS = 2200;
const MIN_ZOOM = 2;
const MAX_ZOOM = 48;

const ICON = {
  prev: 'M4 3H6.5V17H4ZM17 3V17L7.5 10Z',
  next: 'M13.5 3H16V17H13.5ZM3 3V17L12.5 10Z',
  play: 'M5 3L17 10L5 17Z',
  pause: 'M4 3H8.5V17H4ZM11.5 3H16V17H11.5Z',
  plus: 'M10 3V17M3 10H17',
  minus: 'M3 10H17',
  whole: 'M7 3H3V7M13 3H17V7M17 13V17H13M7 17H3V13',
  close: 'M4 4L16 16M16 4L4 16',
};

/** Moves point east here and are turned to face the way they go. */
const ORDER_ICON: Record<OrderKind, string> = {
  move: 'M3 10H16M11 5L16 10L11 15',
  plan: 'M5 18V3H15L12 7L15 11H5',
  attack: 'M4 4L16 16M16 4L4 16M3 13L7 17M17 13L13 17',
  losses: 'M10 3V15M5 10L10 15L15 10',
  airRecon: 'M2 10Q10 2 18 10Q10 18 2 10ZM10 8V12M8 10H12',
  bomb: 'M10 2V11M6 7L10 11L14 7M3 17H17',
  supplyOrder: 'M3 7H17V17H3ZM3 7L10 3L17 7M7 11H13',
  truckOrder: 'M2 8H12V14H2ZM12 10H16L18 13V14H12ZM5 17A1.5 1.5 0 1 0 8 17A1.5 1.5 0 1 0 5 17ZM13 17A1.5 1.5 0 1 0 16 17A1.5 1.5 0 1 0 13 17Z',
  buildDump: 'M3 17V8L10 3L17 8V17ZM7 17V11H13V17',
  stockDump: 'M3 6H17V18H3ZM3 6L10 2L17 6M8 11H12M10 9V13',
  convoyOrder: 'M2 12H18L15 17H5ZM6 12V7H14V12M10 7V3',
  declareInitiative: 'M5 17V3H15L12 7L15 11H5',
  pass: 'M7 4V16M13 4V16',
  endTurn: 'M4 10L8 14L16 5',
};

function Solid({ d, size = 20 }: { d: string; size?: number }) {
  return <svg viewBox="0 0 20 20" width={size} height={size} fill="currentColor" aria-hidden="true"><path d={d} /></svg>;
}
function Line({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d={d} />
    </svg>
  );
}

const plural = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
const reducedMotion = (): boolean => window.matchMedia('(prefers-reduced-motion: reduce)').matches;
const lastWeek = (c: Campaign): number => Math.max(1, c.frames.length - 1);

function frontAt(c: Campaign, week: number): { x: number; y: number } {
  const last = c.frames.length - 1;
  const from = c.frames[Math.min(last, Math.floor(week))].front;
  const to = c.frames[Math.min(last, Math.floor(week) + 1)].front;
  const t = week - Math.floor(week);
  return { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t };
}

export function LiveGame({ id }: { id: number }) {
  return <Theatre source={useLiveGame(id)} gameId={id} />;
}
export function Replay({ file }: { file: string }) {
  return <Theatre source={useReplay(file)} gameId={null} />;
}

/** The map, its playhead and everything around it, for a live game or a saved one. */
function Theatre({ source, gameId }: { source: GameSource; gameId: number | null }) {
  const { campaign } = source;
  const isLive = gameId !== null;
  const [week, setWeek] = useState(1);
  /** The furthest week shown, so a replay keeps its ending to itself. */
  const [seen, setSeen] = useState(1);
  const [playing, setPlaying] = useState(false);
  const [following, setFollowing] = useState(true);
  const [dragging, setDragging] = useState(false);
  const [selected, setSelected] = useState<number | null>(null);
  const [open, setOpen] = useState<'log' | 'thinking' | null>(null);

  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<MapView | null>(null);
  const now = useRef({ campaign, following, week });
  now.current = { campaign, following, week };
  const frames = useRef({ paint: 0, fly: 0, play: 0 });
  const press = useRef<{ px: number; py: number; x: number; y: number; moved: boolean } | null>(null);

  const paint = useCallback(() => {
    if (frames.current.paint) return;
    frames.current.paint = requestAnimationFrame(() => {
      frames.current.paint = 0;
      if (now.current.campaign) view.current?.draw(now.current.campaign);
    });
  }, []);
  const stopFlying = useCallback(() => {
    cancelAnimationFrame(frames.current.fly);
    frames.current.fly = 0;
  }, []);
  const baseZoom = (): number => Math.max(17, Math.min(34, (23 * (canvas.current?.clientWidth ?? 1440)) / 1440));

  const home = useCallback(() => {
    const v = view.current;
    if (!v || !now.current.campaign) return;
    Object.assign(v, frontAt(now.current.campaign, v.week), { z: baseZoom() });
  }, []);

  const fly = (x: number, y: number, z: number): void => {
    const v = view.current;
    if (!v) return;
    stopFlying();
    if (reducedMotion()) {
      Object.assign(v, { x, y, z });
      paint();
      return;
    }
    const from = { x: v.x, y: v.y, z: v.z };
    const started = performance.now();
    const step = (t: number): void => {
      const k = Math.min(1, Math.max(0, (t - started) / 600));
      const e = 1 - (1 - k) ** 3;
      v.x = from.x + (x - from.x) * e;
      v.y = from.y + (y - from.y) * e;
      v.z = from.z * (z / from.z) ** e;
      paint();
      frames.current.fly = k < 1 ? requestAnimationFrame(step) : 0;
    };
    frames.current.fly = requestAnimationFrame(step);
  };

  useEffect(() => {
    const el = canvas.current;
    if (!el) return undefined;
    const v = new MapView(el);
    v.week = now.current.week;
    view.current = v;
    const pending = frames.current;
    const observer = new ResizeObserver(() => {
      if (now.current.following && !pending.fly) home();
      paint();
    });
    observer.observe(el);
    const wheel = (e: WheelEvent): void => {
      e.preventDefault();
      stopFlying();
      const box = el.getBoundingClientRect();
      const z = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, v.z * Math.exp(-e.deltaY * 0.0015)));
      v.zoomAt(e.clientX - box.left, e.clientY - box.top, z);
      setFollowing(false);
      paint();
    };
    el.addEventListener('wheel', wheel, { passive: false });
    void document.fonts?.load('650 15px Archivo').then(paint);
    return () => {
      observer.disconnect();
      el.removeEventListener('wheel', wheel);
      cancelAnimationFrame(pending.paint);
      cancelAnimationFrame(pending.fly);
      cancelAnimationFrame(pending.play);
      Object.assign(pending, { paint: 0, fly: 0, play: 0 });
    };
  }, [home, paint, stopFlying]);

  // A live game opens on its latest week and keeps up; a replay opens on its first.
  const ready = campaign !== null;
  useEffect(() => {
    const c = now.current.campaign;
    if (!ready || !c) return;
    const start = isLive ? lastWeek(c) : 1;
    setWeek(start);
    setSeen(start);
    setPlaying(isLive);
    if (view.current) view.current.week = start;
    home();
    paint();
  }, [ready, isLive, home, paint]);

  const last = campaign ? lastWeek(campaign) : 1;
  const ended = !isLive || source.finished;
  const waiting = playing && week >= last;

  // Playback: glide from week to week, resting on each and longer on big ones.
  useEffect(() => {
    if (!playing) return undefined;
    if (week >= last) {
      if (ended) setPlaying(false);
      return undefined;
    }
    let at = week;
    let hold = 0;
    let previous = performance.now();
    const step = (t: number): void => {
      const { campaign: c, following: follow } = now.current;
      const v = view.current;
      if (!c || !v) return;
      const dt = Math.min(100, t - previous);
      previous = t;
      const end = lastWeek(c);
      if (hold > 0) hold -= dt;
      else {
        const next = Math.floor(at) + 1;
        at += dt / WEEK_MS;
        if (at >= next) {
          at = next;
          hold = weekStory(c, next).point ? EVENT_HOLD_MS : HOLD_MS;
          setWeek(next);
          setSeen((s) => Math.max(s, next));
        }
      }
      v.week = reducedMotion() ? Math.floor(at) : at;
      if (follow && !frames.current.fly) {
        const front = frontAt(c, v.week);
        const ease = reducedMotion() ? 1 : 0.06;
        v.x += (front.x - v.x) * ease;
        v.y += (front.y - v.y) * ease;
      }
      paint();
      frames.current.play = at >= end ? 0 : requestAnimationFrame(step);
    };
    frames.current.play = requestAnimationFrame(step);
    return () => {
      cancelAnimationFrame(frames.current.play);
      frames.current.play = 0;
    };
    // The loop keeps its own place, so a new week must not restart it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, waiting, ended, paint]);

  useEffect(() => {
    if (!view.current) return;
    view.current.selected = selected;
    if (!frames.current.play) view.current.week = week;
    paint();
  }, [campaign, selected, week, paint]);

  const goTo = (target: number): void => {
    if (!campaign) return;
    const w = Math.max(1, Math.min(last, target));
    const from = view.current?.week ?? w;
    setPlaying(isLive && w === last && !source.finished);
    setWeek(w);
    setSeen((s) => Math.max(s, w));
    if (!view.current) return;
    view.current.week = w;
    if (following) {
      const front = frontAt(campaign, w);
      if (Math.abs(from - w) <= 1) fly(front.x, front.y, view.current.z);
      else Object.assign(view.current, front);
    }
  };

  const zoom = (factor: number): void => {
    const v = view.current;
    if (!v) return;
    setFollowing(false);
    fly(v.x, v.y, Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, v.z * factor)));
  };
  const wholeMap = (): void => {
    const el = canvas.current;
    if (!el || !campaign?.scene.map) return;
    const { left, right, top, bottom } = reliefOf(campaign.scene.map).bounds;
    setFollowing(false);
    fly((left + right) / 2, (top + bottom) / 2, Math.min(el.clientWidth / ((right - left) * 1.15), el.clientHeight / ((bottom - top) * 1.25)));
  };
  const toFront = (): void => {
    if (!campaign || !view.current) return;
    setFollowing(true);
    const front = frontAt(campaign, view.current.week);
    fly(front.x, front.y, baseZoom());
  };
  const showUnit = (id: number): void => {
    const unit = frame?.units.find((u) => u.id === id);
    setSelected(id);
    setOpen(null);
    if (!unit || !view.current) return;
    setFollowing(false);
    fly(worldX(unit.hex), worldY(unit.hex), Math.max(view.current.z, baseZoom()));
  };

  const down = (e: PointerEvent<HTMLCanvasElement>): void => {
    if (!view.current) return;
    press.current = { px: e.clientX, py: e.clientY, x: view.current.x, y: view.current.y, moved: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const move = (e: PointerEvent): void => {
    const p = press.current;
    const v = view.current;
    if (!p || !v) return;
    const dx = e.clientX - p.px;
    const dy = e.clientY - p.py;
    if (!p.moved) {
      if (Math.hypot(dx, dy) < 5) return;
      p.moved = true;
      stopFlying();
      setFollowing(false);
      setDragging(true);
    }
    v.x = p.x - dx / v.z;
    v.y = p.y - dy / v.z;
    paint();
  };
  const up = (e: PointerEvent<HTMLCanvasElement>): void => {
    const p = press.current;
    press.current = null;
    setDragging(false);
    if (!p || p.moved || !view.current) return;
    const box = e.currentTarget.getBoundingClientRect();
    setSelected(view.current.pick(e.clientX - box.left, e.clientY - box.top));
    setOpen(null);
  };
  const cancel = (): void => {
    press.current = null;
    setDragging(false);
  };

  const frame = campaign?.frames[Math.min(week, campaign.frames.length - 1)] ?? null;
  const story = campaign ? weekStory(campaign, week) : null;
  const horizon = campaign?.horizon ?? 111;
  const unit = selected !== null && !open ? frame?.units.find((u) => u.id === selected) ?? null : null;
  const percent = (w: number): string => `${(w / horizon) * 100}%`;

  return (
    <div className={open === 'thinking' ? 'theatre with-thinking' : 'theatre'}>
      <canvas
        ref={canvas}
        className="map-fill"
        role="img"
        aria-label={story ? `Map of ${campaign?.scene.scenario ?? 'the campaign'}, week ${week}. ${story.title}` : 'Map of the campaign'}
        style={{ cursor: dragging ? 'grabbing' : 'grab' }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={cancel}
      />
      <div className="theatre-top-shade" />
      <div className="theatre-foot-shade" />

      <header className="theatre-header">
        <div className="theatre-links">
          <a className="quiet" href={link.games}>Games</a>
          <div className="theatre-panels">
            {(isLive ? (['thinking', 'log'] as const) : (['log'] as const)).map((panel) => (
              <button
                key={panel}
                className="quiet"
                aria-expanded={open === panel}
                onClick={() => {
                  setOpen(open === panel ? null : panel);
                  setSelected(null);
                }}
              >
                {panel === 'log' ? 'Log' : 'Thinking'}
              </button>
            ))}
          </div>
        </div>
        {campaign && frame && <Standing campaign={campaign} week={week} names={source.names} usage={source.usage} />}
      </header>

      <div className="theatre-foot">
        <div className="theatre-story" aria-live={playing ? 'off' : 'polite'}>
          {source.error ? (
            <Notice>{source.error}</Notice>
          ) : story ? (
            <>
              <div className="theatre-week">
                {campaign?.scene.scenario ? `${campaign.scene.scenario} · ` : ''}Week {week} of {horizon}
              </div>
              <h1>{story.title}</h1>
              <p>{story.detail}</p>
              {source.cancelled ? <p role="status">This game was cancelled.</p> : isLive && !source.finished && <GameStatus source={source} />}
            </>
          ) : (
            <h1>Loading the map</h1>
          )}
        </div>
        {campaign && (
          <div className="theatre-controls">
            <div className="transport">
              <button className="icon-button" onClick={() => goTo(week - 1)} disabled={week <= 1} aria-label="Previous week"><Solid d={ICON.prev} /></button>
              <button
                className="play"
                onClick={() => setPlaying(!playing)}
                disabled={ended && week >= last}
                aria-label={playing ? 'Pause' : 'Play'}
              >
                <Solid d={playing ? ICON.pause : ICON.play} size={22} />
              </button>
              <button className="icon-button" onClick={() => goTo(week + 1)} disabled={week >= last} aria-label="Next week"><Solid d={ICON.next} /></button>
            </div>
            <div className="theatre-zoom">
              {!following && <button className="to-front" onClick={toFront}>Back to the front</button>}
              <button className="icon-button" onClick={() => zoom(1.45)} aria-label="Zoom in"><Line d={ICON.plus} /></button>
              <button className="icon-button" onClick={() => zoom(1 / 1.45)} aria-label="Zoom out"><Line d={ICON.minus} /></button>
              <button className="icon-button" onClick={wholeMap} aria-label="Show the whole map"><Line d={ICON.whole} /></button>
            </div>
            <div className="timeline">
              <div className="timeline-marks">
                {markedPoints(campaign, seen).map((p) => (
                  <button
                    key={p.id}
                    title={`Week ${p.turn}: ${p.title}`}
                    aria-label={`Week ${p.turn}: ${p.title}`}
                    aria-current={p.turn === week || undefined}
                    style={{ left: percent(p.turn - 0.5) }}
                    onClick={() => goTo(p.turn)}
                  >
                    <span />
                  </button>
                ))}
              </div>
              <div className="timeline-chart">
                <svg viewBox={`0 0 ${horizon} ${campaign.scene.objectives.length}`} preserveAspectRatio="none" aria-hidden="true">
                  <path d={heldArea(campaign, 'Axis', seen)} fill="var(--axis)" />
                  <path d={heldArea(campaign, 'Allied', seen)} fill="var(--allied)" />
                </svg>
                <input
                  type="range"
                  min={1}
                  max={last}
                  value={week}
                  aria-label="Week"
                  aria-valuetext={`Week ${week}`}
                  style={{ width: percent(last) }}
                  onChange={(e) => goTo(Number(e.target.value))}
                />
                <div className="timeline-head" style={{ left: percent(week - 0.5) }} />
              </div>
              <div className="timeline-label">Objectives held each week</div>
            </div>
            {isLive && !source.finished && !source.cancelled && source.control && <GameControl id={gameId} running={source.control.running} />}
            {ended && seen >= last && source.file && <a className="go compact" href={link.report(source.file)}>Match report</a>}
          </div>
        )}
      </div>

      {unit && campaign && (
        <UnitPanel campaign={campaign} unit={unit} detail={source.details.get(week)?.find((u) => u.id === unit.id)} onClose={() => setSelected(null)} />
      )}
      {open === 'log' && campaign && <LogPanel campaign={campaign} week={week} onPick={showUnit} onClose={() => setOpen(null)} />}
      {open === 'thinking' && (
        <div className="thinking">
          {SIDES.map((side) => (
            <ThinkingPanel key={side} side={side} source={source} campaign={campaign} onClose={side === 'Allied' ? () => setOpen(null) : undefined} />
          ))}
        </div>
      )}
    </div>
  );
}

type Phase = 'waiting' | 'thinking' | 'reply';
const PHASE: Record<Phase, string> = { waiting: ' to send a plan', thinking: ' is thinking', reply: ' is writing its plan' };

/** How far the call in progress has come. */
function phaseOf({ planning, calls }: GameSource): Phase {
  const call = calls[calls.length - 1];
  const kind = call && call.side === planning?.side ? call.parts[call.parts.length - 1]?.kind : undefined;
  return kind === 'thinking' || kind === 'reply' ? kind : 'waiting';
}

/** What the game is waiting for: a model can take minutes to answer. */
function GameStatus({ source }: { source: GameSource }) {
  const { planning, failure, control, names } = source;
  const [now, setNow] = useState(Date.now);
  const since = planning?.since;
  useEffect(() => {
    if (since === undefined) return undefined;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [since]);
  const phase = phaseOf(source);
  const lastCall = source.calls[source.calls.length - 1];
  const forced = Boolean(planning && lastCall?.side === planning.side && lastCall.parts.some((part) => part.kind === 'forced'));
  const seconds = since === undefined ? 0 : Math.max(0, Math.floor((now - since) / 1000));
  return (
    <div className="game-status">
      {planning ? (
        <div>
          <span role="status">
            {phase === 'waiting' && 'Waiting for '}
            <strong className={`${planning.side.toLowerCase()}-text`}>{names[planning.side]}</strong>
            {PHASE[phase]}
          </span>
          <span aria-hidden="true">, {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')}</span>
          {forced && <div role="status">The time limit is up: {names[planning.side]} was asked to decide now.</div>}
          {source.timeLimitSecs == null && seconds >= 60 && phase === 'waiting' && <div>A call that times out is tried once more, then the turn is skipped.</div>}
        </div>
      ) : (
        control?.waiting && <div role="status">The game is paused.</div>
      )}
      {source.timeLimitSecs != null && <div>Thinking time limit: {source.timeLimitSecs} seconds per turn.</div>}
      {failure && <div className="game-failure">{names[failure.side]} sent no plan and lost the turn: {failure.reason.slice(0, 240)}</div>}
    </div>
  );
}

/** Holding the models is separate from holding the picture. */
function GameControl({ id, running }: { id: number; running: boolean }) {
  const [error, setError] = useState('');
  const send = async (action: 'play' | 'pause' | 'step' | 'cancel'): Promise<void> => {
    setError('');
    try {
      await sendJson('POST', `/api/games/${id}/${action}`);
    } catch (reason) {
      setError(messageOf(reason));
    }
  };
  return (
    <div className="game-control">
      <button className="quiet" onClick={() => void send(running ? 'pause' : 'play')}>{running ? 'Pause the game' : 'Resume the game'}</button>
      <button className="quiet" onClick={() => void send('step')}>{running ? 'Pause after one step' : 'Play one step'}</button>
      <button
        className="quiet"
        onClick={() => {
          if (window.confirm('Cancel this game? It cannot be resumed, and it will not count. A tournament pairing is played again later.')) void send('cancel');
        }}
      >
        Cancel the game
      </button>
      {error && <span role="alert">{error}</span>}
    </div>
  );
}

/** "41.2k tokens, about $0.034", once the model has been asked anything. */
function usageLine(u: SeatUsage | undefined): string {
  if (!u?.agentTurns) return '';
  const tokens = tokenText(u) === 'unknown' ? 'tokens not reported' : `${tokenText(u)} tokens`;
  return u.costUsd == null ? tokens : `${tokens}, ${costText(u)}`;
}

function Standing({ campaign, week, names, usage }: { campaign: Campaign; week: number; names: Record<Side, string>; usage: GameSource['usage'] }) {
  const frame = campaign.frames[Math.min(week, campaign.frames.length - 1)];
  const cut = (side: Side): string => (frame.cut[side] ? `, ${plural(frame.cut[side], 'unit')} cut off` : '');
  return (
    <div className="standing">
      <div className="standing-axis">
        <div className="standing-name axis-text">{names.Axis}</div>
        <div>Axis, strength {frame.strength.Axis}{cut('Axis')}</div>
        <div>{usageLine(usage?.Axis)}</div>
      </div>
      <div className="pips">
        <strong className="axis-text">{frame.held.Axis}</strong>
        <div role="img" aria-label={`Objectives held: Axis ${frame.held.Axis}, Allied ${frame.held.Allied}, of ${frame.owners.length}`}>
          {campaign.scene.objectives.map((hex, i) => {
            const owner = frame.owners[i];
            const color = owner ? SIDE_COLOR[owner] : '#93a3bd';
            return (
              <svg key={i} viewBox="0 0 24 21" width="22" height="19">
                <title>{whereabouts(campaign, hex) + (owner ? `, held by the ${owner === 'Axis' ? 'Axis' : 'Allies'}` : ', not held')}</title>
                <path d="M1.5 10.5L6.7 1.5H17.3L22.5 10.5L17.3 19.5H6.7Z" fill={owner ? color : 'none'} stroke={color} strokeWidth="2" />
              </svg>
            );
          })}
        </div>
        <strong className="allied-text">{frame.held.Allied}</strong>
      </div>
      <div className="standing-allied">
        <div className="standing-name allied-text">{names.Allied}</div>
        <div>Allied, strength {frame.strength.Allied}{cut('Allied')}</div>
        <div>{usageLine(usage?.Allied)}</div>
      </div>
    </div>
  );
}

const KIND: Record<string, string> = { Armor: 'armour', Motorized: 'motorised infantry', Infantry: 'infantry', Artillery: 'artillery' };

function UnitPanel({ campaign, unit, detail, onClose }: { campaign: Campaign; unit: FrameUnit; detail?: Unit; onClose: () => void }) {
  const known = detail ?? campaign.scene.units.find((u) => u.id === unit.id);
  const kind = KIND[unit.kind] ?? unit.kind.toLowerCase();
  const nation = known?.nationality.replace(/([a-z])([A-Z])/g, '$1 $2');
  const bars: [string, number, number][] = [['Strength', unit.strength, unit.maxStrength]];
  // Saved records follow strength and supply only, so the rest is for live games.
  if (detail) {
    bars.push(['Movement', detail.movement, detail.movement_allowance]);
    bars.push(['Fuel', detail.fuel, detail.fuel_capacity]);
    bars.push(['Ammo', detail.ammo, detail.ammo_capacity]);
  }
  const vehicles = unit.kind === 'Armor' || unit.kind === 'Motorized';
  const note =
    known?.nationality === 'Italian'
      ? 'Draws 1 extra water each week to cook pasta.'
      : unit.side === 'Allied' && vehicles
        ? 'Loses 9% of its fuel to evaporation each week through August 1941, then 6%.'
        : '';
  const supplyNote =
    unit.cutSince !== null
      ? 'Out of supply: from week 2, only units listed in the side\'s supply order and reached from a stocked depot are fed.'
      : '';
  return (
    <aside className="panel unit-panel" aria-label="Unit">
      <div className="unit-title">
        <span className="unit-counter" style={{ background: SIDE_COLOR[unit.side] }}>
          <UnitMark kind={unit.kind} width={40} />
        </span>
        <div>
          <h2>{unit.name}</h2>
          <div className="muted">{nation ? `${nation} ${kind}` : `${unit.side} ${kind}`}</div>
        </div>
        <button className="close" onClick={onClose} aria-label="Close"><Line d={ICON.close} /></button>
      </div>
      {unit.cutSince !== null && <p className="cut-off">Cut off. No supply line since week {unit.cutSince}.</p>}
      {!!detail?.cohesion && <p className="muted">Cohesion {detail.cohesion > 0 ? `+${detail.cohesion}` : detail.cohesion}. {detail.cohesion <= -26 ? 'Disorganized: it cannot move, attack or defend.' : detail.cohesion < 0 ? 'It recovers 5 for each Operations Stage it does nothing.' : 'Won by driving enemies from their ground.'}</p>}
      {detail?.contact && <p className="muted">Engaged: it spends 4 movement points to break off before moving. Clears at the end of the Operations Stage.</p>}
      <dl>
        {bars.filter(([, , max]) => max > 0).map(([label, value, max]) => (
          <div key={label}>
            <div className="bar-label"><dt>{label}</dt><dd>{value} of {max}</dd></div>
            <div className="bar"><div style={{ width: `${Math.min(100, (value / max) * 100)}%` }} /></div>
          </div>
        ))}
      </dl>
      {note && <p className="muted">{note}</p>}
      {supplyNote && <p className="muted">{supplyNote}</p>}
    </aside>
  );
}

/** What one side's model is asked and answers, as it arrives. */
function ThinkingPanel({ side, source, campaign, onClose }: { side: Side; source: GameSource; campaign: Campaign | null; onClose?: () => void }) {
  const { calls, names, planning } = source;
  const own = calls.filter((call) => call.side === side);
  const usage = source.usage?.[side];
  const panel = useRef<HTMLElement>(null);
  /** Follow the text until the reader scrolls up. */
  const atEnd = useRef(true);
  useEffect(() => {
    const el = panel.current;
    if (el && atEnd.current) el.scrollTop = el.scrollHeight;
  }, [calls]);
  return (
    <aside
      ref={panel}
      className={`panel thinking-panel thinking-${side.toLowerCase()}`}
      aria-label={`${side} thinking`}
      tabIndex={0}
      onScroll={(e) => {
        const el = e.currentTarget;
        atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
    >
      <div className="log-title">
        <div>
          <h2 className={`${side.toLowerCase()}-text`}>{names[side]}</h2>
          {usage && usage.agentTurns > 0 && <UsageDetail usage={usage} />}
        </div>
        {onClose && <button className="close" onClick={onClose} aria-label="Close"><Line d={ICON.close} /></button>}
      </div>
      {own.length === 0 && <p className="muted">Nothing yet. This fills in when the model is asked for its next plan.</p>}
      {own.map((call, i) => {
        const answering = call === calls[calls.length - 1] && planning?.side === side;
        const has = (kind: ThoughtPart['kind']): boolean => call.parts.some((part) => part.kind === kind);
        return (
          <section key={i} className="call">
            <h3>Week {call.turn}</h3>
            {call.parts.map((part, j) =>
              part.kind === 'reply' ? (
                <PlanCard key={j} text={part.text} side={side} turn={call.turn} campaign={campaign} writing={answering && j === call.parts.length - 1} />
              ) : (
                <CallPart key={j} part={part} />
              ),
            )}
            {has('reply') && !has('thinking') && <p className="muted">No reasoning was shared for this plan.</p>}
            {answering && !has('reply') && !has('thinking') && !has('failed') && <p className="muted">No answer yet.</p>}
          </section>
        );
      })}
    </aside>
  );
}

/** The detail behind the totals in the header. */
function UsageDetail({ usage }: { usage: SeatUsage }) {
  const { agentTurns, inputTokens, cachedTokens, outputTokens, reasoningTokens, modelMs } = usage;
  return (
    <div className="usage-detail">
      <div>{plural(agentTurns, 'model call')}, {timeText(modelMs)}</div>
      {usage.uncounted < agentTurns && (
        <div>
          {shortCount(inputTokens)} tokens in{cachedTokens > 0 && ` (${shortCount(cachedTokens)} cached)`}, {shortCount(outputTokens)} out
          {reasoningTokens > 0 && ` (${shortCount(reasoningTokens)} reasoning)`}
        </div>
      )}
    </div>
  );
}

/** The orders in a reply, unit by unit. The reply itself stays one click away, and is shown when no order can be read. */
function PlanCard({ text, side, turn, campaign, writing }: { text: string; side: Side; turn: number; campaign: Campaign | null; writing: boolean }) {
  const orders = useMemo(() => readOrders(text), [text]);
  const groups = useMemo(() => describePlan(campaign, turn, orders), [campaign, turn, orders]);
  const prose = useMemo(() => readProse(text), [text]);
  // One order to a line; the text is otherwise what the model wrote.
  const raw = <pre className="call-reply">{text.trim().replace(/\},\s*\{/g, '},\n{')}</pre>;
  if (!groups.length) {
    if (writing) {
      return prose
        ? <div className="plan"><p className="plan-prose">{prose}</p><p className="muted">Writing the plan.</p></div>
        : <p className="muted">Writing the plan.</p>;
    }
    return raw;
  }
  return (
    <div className="plan">
      {prose && <p className="plan-prose">{prose}</p>}
      <h4>Plan</h4>
      <ol className="plain-list">
        {groups.map((group, i) => (
          <li key={i} className={group.name ? undefined : 'plan-close'}>
            {group.name && (
              <div className="plan-unit">
                {group.unit && <span className="unit-counter" style={{ background: SIDE_COLOR[side] }}><UnitMark kind={group.unit.kind} width={24} /></span>}
                <strong>{group.name}</strong>
              </div>
            )}
            {group.lines.map((line, j) => (
              <div key={j} className="plan-line">
                <span className="plan-icon" style={{ color: SIDE_COLOR[side], transform: line.heading ? `rotate(${line.heading}deg)` : undefined }}>
                  <Line d={ORDER_ICON[line.kind]} />
                </span>
                <div>
                  {line.text}
                  {line.hexes !== null && line.hexes > 0 && <span className="muted"> ({plural(line.hexes, 'hex', 'hexes')})</span>}
                  {line.note && <p className="plan-note">{line.note}</p>}
                </div>
              </div>
            ))}
          </li>
        ))}
      </ol>
      {writing ? <p className="muted">Still writing.</p> : <details className="muted"><summary>Raw reply</summary>{raw}</details>}
    </div>
  );
}

/** The map symbol for a kind of unit. */
function UnitMark({ kind = '', width }: { kind?: string; width: number }) {
  return (
    <svg viewBox="0 0 54 36" width={width} height={(width * 36) / 54} fill="none" stroke="#141d33" strokeWidth="3" aria-hidden="true">
      <rect x="2" y="2" width="50" height="32" />
      <path d={UNIT_GLYPH[kind] ?? ''} />
    </svg>
  );
}

function CallPart({ part: { kind, text } }: { part: ThoughtPart }) {
  if (kind === 'thinking') return <p className="call-thinking">{text.trim()}</p>;
  if (kind === 'retrying') return <p className="muted">The connection failed, so it was asked again: {text}</p>;
  if (kind === 'forced') return <p className="call-forced">{text}</p>;
  if (kind === 'failed') return <p className="game-failure">No usable plan: {text.slice(0, 400)}</p>;
  if (!text) return null;
  return (
    <details className="muted">
      <summary>Input prompt</summary>
      <pre className="call-prompt">{text}</pre>
    </details>
  );
}

function LogPanel({ campaign, week, onPick, onClose }: { campaign: Campaign; week: number; onPick: (id: number) => void; onClose: () => void }) {
  const orders = weekOrders(campaign, week);
  const { pasta, evaporation, cut, shortages, trucked, dumpLosses, convoy } = weekUpkeep(campaign, week);
  const weekDumps = campaign.story.weeks[Math.min(week - 1, campaign.story.weeks.length - 1)]?.dumps ?? [];
  const units = campaign.frames[Math.min(week, campaign.frames.length - 1)].units;
  const fielded = new Set(units.map((u) => u.id));
  const names = new Map<number, string>();
  for (const u of campaign.scene.units ?? []) names.set(u.id, u.name);
  for (const u of units) names.set(u.id, u.name);
  const depotNames = new Map<string, string>();
  for (const d of campaign.scene.depots ?? []) depotNames.set(`${d.hex.q},${d.hex.r}`, d.name);
  const supplyOrder = (side: Side): string => {
    const facts = campaign.story.weeks[Math.min(week - 1, campaign.story.weeks.length - 1)]?.sides[side];
    const order = facts?.supply_order ?? [];
    return order.length ? order.map((id) => names.get(id) ?? `unit ${id}`).join(' → ') : 'none';
  };
  const truckOrder = (side: Side): string => {
    const facts = campaign.story.weeks[Math.min(week - 1, campaign.story.weeks.length - 1)]?.sides[side];
    const assignments = (facts?.truck_order ?? []).filter(
      (assignment) => assignment.unit == null || fielded.has(assignment.unit),
    );
    if (!assignments.length) return 'none';
    return describeTruckOrder(
      assignments,
      (id) => names.get(id) ?? `unit ${id}`,
      (route) => depotNames.get(`${route.q},${route.r}`) ?? `route ${route.q},${route.r}`,
    );
  };
  const upkeep: [string, string][] = [];
  if (pasta.length) upkeep.push([`${plural(pasta.length, 'unit')} drew extra water for pasta`, pasta.join(', ')]);
  if (evaporation.length) {
    const total = evaporation.reduce((sum, e) => sum + e.amount, 0);
    upkeep.push([`${plural(total, 'point')} of fuel lost to evaporation`, evaporation.map((e) => `${e.subject} (${e.amount})`).join(', ')]);
  }
  if (shortages.length) {
    upkeep.push([
      `${plural(shortages.length, 'unit')} went short`,
      shortages
        .map((s) => {
          const cost = [
            s.strengthLost ? `${plural(s.strengthLost, 'strength step')}` : '',
          ].filter(Boolean).join(' and ');
          return `${s.name}: ${s.reason}${s.demand ? `, needed ${s.demand}` : ''}${cost ? `, lost ${cost}` : ''}`;
        })
        .join('; '),
    ]);
  }
  if (trucked.length) {
    upkeep.push([`${plural(trucked.length, 'unit')} supplied by truck`, trucked.join(', ')]);
  }
  if (dumpLosses.length) {
    upkeep.push([
      `${plural(dumpLosses.length, 'forward dump')} lost`,
      dumpLosses
        .map((loss) => `${loss.name}${loss.by ? ` to the ${loss.by === 'Axis' ? 'Axis' : 'Allies'}` : ''}, ${plural(loss.stock, 'supply point')} lost`)
        .join('; '),
    ]);
  }
  upkeep.push([
    `${units.length - cut.length} of ${plural(units.length, 'unit')} in supply`,
    cut.length ? `Cut off: ${cut.join(', ')}` : 'Every unit has a supply line.',
  ]);
  return (
    <aside className="panel log-panel" aria-label="Log">
      <div className="log-title">
        <h2>Week {week}</h2>
        <button className="close" onClick={onClose} aria-label="Close"><Line d={ICON.close} /></button>
      </div>
      {orders.length === 0 && <p className="log-row muted">No orders recorded this week.</p>}
      {orders.map((order, i) => {
        const body = (
          <>
            <span className="swatch" style={{ background: SIDE_COLOR[order.side] }} />
            {order.text}
            {order.refused && <span className="refused">Refused: {order.refused}</span>}
          </>
        );
        const id = order.unit;
        return id !== null && fielded.has(id) ? (
          <button key={i} className="log-row" onClick={() => onPick(id)}>{body}</button>
        ) : (
          <div key={i} className="log-row">{body}</div>
        );
      })}
      <div className="log-row muted">Next week's Axis supply order: {supplyOrder('Axis')}</div>
      <div className="log-row muted">Next week's Allied supply order: {supplyOrder('Allied')}</div>
      <div className="log-row muted">Next week's Axis truck order: {truckOrder('Axis')}</div>
      <div className="log-row muted">Next week's Allied truck order: {truckOrder('Allied')}</div>
      {weekDumps.map((dump) => (
        <div key={`${dump.side}:${dump.hex.q},${dump.hex.r}`} className="log-row muted">
          {dump.side} forward dump at {whereabouts(campaign, dump.hex)}: {describeStock(dump.stock)}
        </div>
      ))}
      {upkeep.map(([title, text]) => (
        <details key={title} className="log-row muted">
          <summary>{title}</summary>
          <p>{text}</p>
        </details>
      ))}
      {convoy > 0 && <div className="log-row muted">Axis convoy landed {plural(convoy, 'ton')}</div>}
    </aside>
  );
}
