import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AnalysisResponse, DepotView, Event, GameMap, Hex, Side, Unit, WsMessage } from './types';
import HexMap from './components/HexMap';
import EventFeed from './components/EventFeed';
import MatchReport from './components/MatchReport';
import UnitDetail from './components/UnitDetail';
import Scoreboard from './components/Scoreboard';
import Commentary from './components/Commentary';
import FormStrips from './components/FormStrips';
import TurningPoints from './components/TurningPoints';
import { buildStory } from './story';
import type { RecordFile, Scene, Story } from './story';
import { createCommentator } from './commentary';
import { buildTurningPoints } from './turning-points';
import type { GoalMarker } from './components/HexMap';

interface GameInfo {
  id: number;
  allied: string;
  axis: string;
}

interface ReplayInfo {
  file: string;
}

interface Spectate {
  scenario: string;
  horizon: number;
  map: GameMap | null;
  objectives: Hex[];
  depots: DepotView[];
  units: Unit[];
  events: Event[];
  turn: number;
  stage: number;
  active: Side;
  winner: Side | null;
  gameOver: boolean;
  allied: string;
  axis: string;
  done: { winner: Side | null; turns: number; illegal_allied: number; illegal_axis: number } | null;
}

function applyEventsToUnits(units: Unit[], events: Event[]): Unit[] {
  let next = units;
  for (const ev of events) {
    if ((ev.type === 'move' || ev.type === 'retreat') && ev.unit != null && ev.to) {
      const unitId = ev.unit;
      const to = ev.to;
      next = next.map((u) => (u.id === unitId && u.hex ? { ...u, hex: to } : u));
    } else if (ev.type === 'elimination' && ev.unit != null) {
      const unitId = ev.unit;
      next = next.map((u) => (u.id === unitId ? { ...u, hex: null } : u));
    } else if (ev.type === 'reinforcement' && ev.unit != null && ev.hex) {
      const unitId = ev.unit;
      if (!next.some((u) => u.id === unitId)) {
        next = [
          ...next,
          {
            id: unitId,
            name: ev.name ?? '?',
            side: ev.side ?? 'Allied',
            nationality: ev.side === 'Axis' ? 'German' : 'British',
            kind: ev.kind ?? 'Infantry',
            strength: ev.strength ?? 1,
            max_strength: ev.strength ?? 1,
            movement: 0,
            movement_allowance: 0,
            fuel: 0,
            fuel_capacity: 0,
            supply: 'InSupply',
            missions: 0,
            missions_allowance: 0,
            ammo: 0,
            ammo_capacity: 0,
            water: 0,
            water_capacity: 0,
            hex: ev.hex,
            has_attacked: false,
          },
        ];
      }
    }
  }
  return next;
}

export default function App() {
  const [games, setGames] = useState<GameInfo[]>([]);
  const [replays, setReplays] = useState<ReplayInfo[]>([]);
  const [spec, setSpec] = useState<Spectate | null>(null);
  const [analysis, setAnalysis] = useState<AnalysisResponse | null>(null);
  const [mode, setMode] = useState('');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const [replayBuffer, setReplayBuffer] = useState<Event[]>([]);
  const [playhead, setPlayhead] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(1);
  const [theater, setTheater] = useState(false);
  /** The firehose stays behind a toggle; turning points and commentary are the default view. */
  const [showLog, setShowLog] = useState(false);
  /** The record of the replay being watched: refusals, orders and all. */
  const [record, setRecord] = useState<RecordFile | null>(null);
  /** The replay's opening board — map, objectives, depots, starting units. The
   *  story is cut from this, not from the live units, or every event would
   *  rebuild 111 weeks. */
  const [board, setBoard] = useState<Scene | null>(null);
  const isReplayRef = useRef(false);

  const refresh = useCallback(async () => {
    try {
      const [g, r] = await Promise.all([
        fetch('/api/games').then((res) => res.json()),
        fetch('/api/replays').then((res) => res.json()),
      ]);
      setGames(g);
      setReplays(r);
    } catch {
      /* server not up yet */
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (!isReplayRef.current || !playing) return;
    if (playhead >= replayBuffer.length) return;
    const tick = setTimeout(() => {
      const ev = replayBuffer[playhead];
      setSpec((s) =>
        s
          ? {
              ...s,
              // The replay stream sends no `state` messages, so the week comes
              // off the event itself: without this the scoreboard says week 0 for
              // the whole game.
              turn: ev.turn ?? s.turn,
              events: [...s.events, ev],
              units: applyEventsToUnits(s.units, [ev]),
            }
          : s,
      );
      setPlayhead((p) => p + 1);
    }, 150 / speed);
    return () => clearTimeout(tick);
  }, [playing, speed, playhead, replayBuffer]);

  const connect = useCallback((url: string) => {
    wsRef.current?.close();
    const ws = new WebSocket(url);
    wsRef.current = ws;
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data) as WsMessage;
      if (msg.type === 'snapshot') {
        setBoard({
          map: msg.map,
          objectives: msg.objectives,
          depots: msg.depots,
          units: msg.units,
          horizon: msg.horizon,
        });
        setSpec({
          scenario: msg.scenario,
          horizon: msg.horizon,
          map: msg.map,
          objectives: msg.objectives,
          depots: msg.depots,
          units: msg.units,
          events: [],
          turn: msg.turn,
          stage: msg.stage,
          active: msg.active,
          winner: msg.winner,
          gameOver: msg.game_over,
          allied: msg.allied,
          axis: msg.axis,
          done: null,
        });
      } else if (msg.type === 'events') {
        if (isReplayRef.current) {
          setReplayBuffer((prev) => [...prev, ...msg.events]);
        } else {
          setSpec((s) =>
            s
              ? {
                  ...s,
                  events: [...s.events, ...msg.events],
                  units: applyEventsToUnits(s.units, msg.events),
                }
              : s,
          );
        }
      } else if (msg.type === 'state') {
        setSpec((s) =>
          s
            ? {
                ...s,
                units: msg.units,
                turn: msg.turn,
                stage: msg.stage,
                active: msg.active,
                winner: msg.winner,
                gameOver: msg.game_over,
              }
            : s,
        );
      } else if (msg.type === 'done') {
        // A replay streams its whole buffer at once, so `done` arrives while the
        // first event is still on screen: pausing here left every replay frozen on
        // week 1. The playhead stops the loop when it runs out of events.
        setSpec((s) =>
          s
            ? {
                ...s,
                gameOver: true,
                winner: msg.winner,
                done: {
                  winner: msg.winner,
                  turns: msg.turns,
                  illegal_allied: msg.illegal_allied,
                  illegal_axis: msg.illegal_axis,
                },
              }
            : s,
        );
      }
    };
  }, []);

  const startGame = async () => {
    const r = await fetch('/api/games', { method: 'POST' });
    const { id } = await r.json();
    setMode(`live #${id}`);
    isReplayRef.current = false;
    setAnalysis(null);
    setRecord(null);
    setBoard(null);
    setShowLog(true);
    connect(`ws://${location.host}/ws/spectate/${id}`);
    refresh();
  };

  const spectate = (id: number) => {
    setMode(`live #${id}`);
    isReplayRef.current = false;
    setAnalysis(null);
    setRecord(null);
    setBoard(null);
    setShowLog(true);
    connect(`ws://${location.host}/ws/spectate/${id}`);
  };

  const replay = (file: string) => {
    setMode(`replay ${file}`);
    isReplayRef.current = true;
    setReplayBuffer([]);
    setPlayhead(0);
    setPlaying(true);
    setSpec(null);
    setRecord(null);
    setBoard(null);
    setShowLog(false);
    // The record holds what the stream does not: refusals, the orders behind
    // them, and what was accepted. One fetch, then the broadcast is arithmetic.
    fetch(`/api/replay/${encodeURIComponent(file)}`)
      .then((r) => (r.ok ? r.json() : null))
      .then((rec) => setRecord(rec))
      .catch(() => setRecord(null));
    connect(`ws://${location.host}/ws/replay/${file}`);
    fetch(`/api/analyze/${file}`)
      .then((r) => (r.ok ? r.json() : null))
      .then((a) => setAnalysis(a))
      .catch(() => setAnalysis(null));
  };

  // The record cut into weeks, once per (record, board) — not per event.
  const story = useMemo<Story | null>(
    () => (record && board ? buildStory(record, board) : null),
    [record, board],
  );
  const commentator = useMemo(() => (story ? createCommentator(story) : null), [story]);
  const turningPoints = useMemo(() => (story ? buildTurningPoints(story) : []), [story]);

  // The week on screen: the last event played, not `spec.turn`, because the
  // replay stream never sends a state message.
  const week = useMemo(() => {
    let turn = spec?.turn ?? 0;
    for (let i = (spec?.events.length ?? 0) - 1; i >= 0; i -= 1) {
      const t = spec!.events[i].turn;
      if (typeof t === 'number') {
        turn = t;
        break;
      }
    }
    return turn;
  }, [spec?.events, spec?.turn]);

  const weekState = story ? story.weeks[Math.min(story.weeks.length - 1, Math.max(0, week - 1))] : null;
  const playedWeeks = story?.weeks.length ?? 0;
  const scrubWeek = Math.min(Math.max(1, playedWeeks), Math.max(1, week));

  // Objectives in map order, so the scoreboard's dots line up between the sides.
  const objectiveNames = useMemo(() => {
    if (!story) return [];
    const names = [
      ...new Set([
        ...story.opening.Allied,
        ...story.opening.Axis,
        ...story.opening.contested,
        ...story.opening.unheld,
      ]),
    ];
    return names;
  }, [story]);

  // One marker per standing order, drawn from where the unit actually stands:
  // the plan is the record's, the position is the frame's.
  const goals = useMemo<GoalMarker[]>(() => {
    if (!weekState) return [];
    const markers: GoalMarker[] = [];
    for (const goal of weekState.goals) {
      const unit = spec?.units.find((u) => u.id === goal.unit);
      if (!unit?.hex) continue;
      markers.push({
        unit: goal.unit,
        from: unit.hex,
        to: goal.at,
        label: goal.label,
        weeksUnchanged: goal.weeksUnchanged,
        refused: goal.refused,
        side: goal.side,
        declared: goal.declared,
      });
    }
    return markers;
  }, [weekState, spec?.units]);

  /** Jump the replay to the first event of a week, rebuilding the frame from the
   *  opening board: the same arithmetic forwards, just further. */
  const seekToTurn = useCallback(
    (turn: number) => {
      if (!isReplayRef.current || !board) return;
      // The *end* of the week, not its first event: the last event played decides
      // which week the header and the scoreboard claim to be showing.
      const at = replayBuffer.findIndex((ev) => (ev.turn ?? 0) > turn);
      const index = at < 0 ? replayBuffer.length : at;
      let units = board.units;
      for (let i = 0; i < index; i += 1) units = applyEventsToUnits(units, [replayBuffer[i]]);
      setPlayhead(index);
      setSpec((s) => (s ? { ...s, turn, events: replayBuffer.slice(0, index), units } : s));
    },
    [board, replayBuffer],
  );

  const focusHex = useMemo(() => {
    if (!spec || spec.events.length === 0) return null;
    const ev = spec.events[spec.events.length - 1];
    switch (ev.type) {
      case 'move':
      case 'retreat':
        return ev.to ?? null;
      case 'attack': {
        const d = spec.units.find((u) => u.id === ev.defender);
        return d?.hex ?? null;
      }
      case 'bomb':
      case 'airRecon':
        return ev.target ?? null;
      case 'reinforcement':
        return ev.hex ?? null;
      default:
        return null;
    }
  }, [spec]);

  const toggleTheater = () => {
    const next = !theater;
    setTheater(next);
    if (next) {
      document.documentElement.requestFullscreen?.().catch(() => {});
    } else if (document.fullscreenElement) {
      document.exitFullscreen?.().catch(() => {});
    }
  };

  useEffect(() => {
    const onFs = () => {
      if (!document.fullscreenElement) setTheater(false);
    };
    document.addEventListener('fullscreenchange', onFs);
    return () => document.removeEventListener('fullscreenchange', onFs);
  }, []);

  return (
    <div className={theater ? 'app theater' : 'app'}>
      <header className="header">
        <h1>Campaign for North Africa</h1>
        <span className="sub">AI BENCHMARK · SPECTATOR</span>
        <span className="spacer" />
        <button className="btn" style={{ width: 'auto' }} onClick={toggleTheater} title="Fullscreen spectate">
          {theater ? '⤢ Exit fullscreen' : '⛶ Fullscreen'}
        </button>
        <button className="btn primary" style={{ width: 'auto' }} onClick={startGame}>
          ▶ Start new game
        </button>
      </header>

      <aside className="sidebar">
        {story && <TurningPoints points={turningPoints} turn={week} onSeek={seekToTurn} />}
        <Commentary commentator={commentator} turn={week} onSeek={seekToTurn} />
        <div className="panel">
          <h2>Live games</h2>
          {games.length === 0 && <div className="empty" style={{ padding: 8 }}>None running</div>}
          {games.map((g) => (
            <button className="btn" key={g.id} onClick={() => spectate(g.id)}>
              #{g.id} · {g.allied} vs {g.axis}
            </button>
          ))}
        </div>
        <div className="panel">
          <h2>Replays</h2>
          {replays.length === 0 && <div className="empty" style={{ padding: 8 }}>None yet</div>}
          {replays.map((r) => (
            <button className="btn" key={r.file} onClick={() => replay(r.file)}>
              {r.file}
            </button>
          ))}
        </div>
        <div className="panel">
          <h2>Legend</h2>
          <div className="legend">
            <span><span className="dot" style={{ background: 'var(--allied)' }} />Allied</span>
            <span><span className="dot" style={{ background: 'var(--axis)' }} />Axis</span>
            <span><span className="dot" style={{ background: 'var(--accent)' }} />Objective</span>
            <span><span className="dot" style={{ background: 'var(--sand)' }} />Desert</span>
            <span><span className="dot" style={{ background: 'var(--sea)' }} />Sea</span>
          </div>
        </div>
      </aside>

      <main className="main">
        <div className="map-wrap">
          <div className="statusbar">
            <span>Mode: <b>{mode || '—'}</b></span>
            {spec && (
              <>
                <span>Allied: <b>{spec.allied}</b></span>
                <span>Axis: <b>{spec.axis}</b></span>
                {/* The result is the one thing a replay must not spoil: the server
                    sends `done` with the whole stream, so it waits for the end. */}
                {spec.done && (!isReplayRef.current || playhead >= replayBuffer.length) && (
                  <>
                    <span style={{ color: 'var(--accent)' }}>
                      Result: <b>{spec.done.winner ?? 'draw'}</b>
                    </span>
                    <span>Illegal: <b>{spec.done.illegal_allied}/{spec.done.illegal_axis}</b></span>
                  </>
                )}
              </>
            )}
            <span style={{ marginLeft: 'auto', display: 'inline-flex', gap: 8, alignItems: 'center' }}>
              {mode.startsWith('replay') && (
                <>
                  <button
                    className="btn"
                    style={{ width: 'auto', padding: '2px 10px' }}
                    onClick={() => setPlaying((p) => !p)}
                  >
                    {playing ? '⏸ Pause' : '▶ Play'}
                  </button>
                  {[1, 2, 4].map((s) => (
                    <button
                      key={s}
                      className="btn"
                      style={{
                        width: 'auto',
                        padding: '2px 8px',
                        ...(speed === s
                          ? { borderColor: 'var(--accent)', color: 'var(--accent)' }
                          : {}),
                      }}
                      onClick={() => setSpeed(s)}
                    >
                      {s}×
                    </button>
                  ))}
                </>
              )}
              <button
                className="btn"
                style={{ width: 'auto', padding: '2px 10px' }}
                onClick={() => setShowLog((shown) => !shown)}
              >
                {showLog ? 'Hide log' : 'Full log'}
              </button>
            </span>
          </div>
          {isReplayRef.current && story && playedWeeks > 0 && (
            <div className="scrubber">
              <button
                className="btn"
                style={{ width: 'auto', padding: '2px 8px' }}
                disabled={scrubWeek <= 1}
                onClick={() => {
                  setPlaying(false);
                  seekToTurn(scrubWeek - 1);
                }}
                aria-label="Previous week"
              >
                ‹
              </button>
              <input
                type="range"
                min={1}
                max={playedWeeks}
                step={1}
                value={scrubWeek}
                list="week-checkpoints"
                aria-label="Week"
                onChange={(e) => {
                  setPlaying(false);
                  seekToTurn(Number(e.target.value));
                }}
              />
              <datalist id="week-checkpoints">
                {story.weeks.map((w) => (
                  <option key={w.turn} value={w.turn} />
                ))}
              </datalist>
              <button
                className="btn"
                style={{ width: 'auto', padding: '2px 8px' }}
                disabled={scrubWeek >= playedWeeks}
                onClick={() => {
                  setPlaying(false);
                  seekToTurn(scrubWeek + 1);
                }}
                aria-label="Next week"
              >
                ›
              </button>
              <span className="scrubber-label">
                week {scrubWeek} / {playedWeeks}
              </span>
            </div>
          )}
          <Scoreboard
            week={weekState}
            horizon={story?.horizon ?? spec?.horizon ?? 0}
            objectives={objectiveNames}
            names={{ allied: spec?.allied ?? 'Allied', axis: spec?.axis ?? 'Axis' }}
          />
          {story && <FormStrips weeks={story.weeks} turn={week} />}
          {spec?.map ? (
            <>
              <HexMap
                map={spec.map}
                units={spec.units}
                depots={spec.depots}
                objectives={spec.objectives}
                selectedId={selectedId}
                onSelect={(u) => setSelectedId(u ? u.id : null)}
                focusHex={focusHex}
                goals={goals}
              />
              {(() => {
                const sel = spec.units.find((u) => u.id === selectedId);
                return sel ? <UnitDetail unit={sel} onClose={() => setSelectedId(null)} /> : null;
              })()}
            </>
          ) : (
            <div className="empty">Start or spectate a game to watch it unfold.</div>
          )}
        </div>
        {analysis && <MatchReport analysis={analysis} />}
        {showLog && <EventFeed events={spec?.events ?? []} units={spec?.units ?? []} map={spec?.map ?? null} />}
      </main>
    </div>
  );
}
