import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  AnalysisResponse,
  ControlInfo,
  DepotView,
  Event,
  GameMap,
  Hex,
  PlayerInfo,
  Side,
  Unit,
  WsMessage,
} from './types';
import HexMap from './components/HexMap';
import EventFeed from './components/EventFeed';
import MatchReport from './components/MatchReport';
import UnitDetail from './components/UnitDetail';
import Scoreboard from './components/Scoreboard';
import Commentary from './components/Commentary';
import FormStrips from './components/FormStrips';
import TurningPoints from './components/TurningPoints';
import SetupWizard from './SetupWizard';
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

type StepSize = 'week' | 'stage' | 'decision';

interface MemoryService {
  url: string;
  reachable: boolean;
}

function memorySummary(player: PlayerInfo): string {
  if (!player.memory) return 'no memory';
  const memory = player.memory;
  if (!memory.reachable) return `memory ${memory.player} · memory offline`;
  const games = memory.games;
  const count = games == null ? 'prior games unknown' : `${games} prior game${games === 1 ? '' : 's'}`;
  return `memory ${memory.player} · ${memory.mode} · ${count}`;
}

function playerLine(player: PlayerInfo): string {
  const effort = player.thinking.reasoning_effort ?? 'default';
  const provider = player.provider_name
    ? `${player.provider_name} · ${player.provider ?? 'provider'}`
    : (player.provider ?? 'unknown');
  return `${provider} · ${player.model} · reasoning ${effort} · ${memorySummary(player)}`;
}

const emptyDraft = {
  id: '',
  name: '',
  provider: 'OpenAiCompatible',
  model: '',
  base_url: '',
  api_key: '',
  reasoning_effort: 'minimal',
  temperature: '0',
  max_tokens: '',
  json_mode: false,
  memory: true,
  memory_id: '',
  memory_mode: 'both',
};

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
  const [players, setPlayers] = useState<PlayerInfo[]>([]);
  const [memoryService, setMemoryService] = useState<MemoryService | null>(null);
  const [wizardOpen, setWizardOpen] = useState(false);
  const [rosterLoaded, setRosterLoaded] = useState(false);
  const wizardInitRef = useRef(false);
  const [showPicker, setShowPicker] = useState(false);
  const [pickedAllied, setPickedAllied] = useState('');
  const [pickedAxis, setPickedAxis] = useState('');
  const [pickerError, setPickerError] = useState('');
  const [builderOpen, setBuilderOpen] = useState(false);
  const [builderError, setBuilderError] = useState('');
  const [savingPlayer, setSavingPlayer] = useState(false);
  const [draft, setDraft] = useState(emptyDraft);
  const [liveId, setLiveId] = useState<number | null>(null);
  const [control, setControl] = useState<ControlInfo | null>(null);
  const [stepSize, setStepSize] = useState<StepSize>('week');
  const [spec, setSpec] = useState<Spectate | null>(null);
  const [analysis, setAnalysis] = useState<AnalysisResponse | null>(null);
  const [mode, setMode] = useState('');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const liveIdRef = useRef<number | null>(null);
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
      const [g, r, p] = await Promise.all([
        fetch('/api/games').then((res) => res.json()),
        fetch('/api/replays').then((res) => res.json()),
        fetch('/api/players').then((res) => res.json()),
      ]);
      setGames(g);
      setReplays(r);
      setPlayers(p.players ?? []);
      setMemoryService(p.memory_service ?? null);
      setRosterLoaded(true);
    } catch {
      /* server not up yet */
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (!rosterLoaded || wizardInitRef.current) return;
    wizardInitRef.current = true;
    if (players.length === 0) setWizardOpen(true);
  }, [rosterLoaded, players.length]);

  useEffect(() => {
    if (players.length === 0) {
      setPickedAllied('');
      setPickedAxis('');
      return;
    }
    setPickedAllied((current) =>
      current && players.some((player) => player.id === current) ? current : players[0].id,
    );
  }, [players]);

  useEffect(() => {
    if (players.length === 0) return;
    setPickedAxis((current) => {
      if (current && players.some((player) => player.id === current) && current !== pickedAllied) {
        return current;
      }
      return players.find((player) => player.id !== pickedAllied)?.id ?? players[0].id;
    });
  }, [players, pickedAllied]);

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
        if (!isReplayRef.current) {
          setRecord({ horizon: msg.horizon, decisions: [], events: [] });
          setControl({
            turn: msg.turn,
            stage: msg.stage,
            waiting: false,
            running: false,
            finished: false,
          });
        }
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
          setRecord((r) =>
            r ? { ...r, events: [...(r.events ?? []), ...msg.events] } : r,
          );
        }
      } else if (msg.type === 'history') {
        if (!isReplayRef.current) {
          setRecord((r) => (r ? { ...r, events: msg.events, decisions: msg.decisions } : r));
          setSpec((s) => (s ? { ...s, events: msg.events } : s));
        }
      } else if (msg.type === 'decision') {
        if (!isReplayRef.current) {
          setRecord((r) =>
            r ? { ...r, decisions: [...(r.decisions ?? []), msg.decision] } : r,
          );
        }
      } else if (msg.type === 'control') {
        setControl({
          turn: msg.turn,
          stage: msg.stage,
          waiting: msg.waiting,
          running: msg.running,
          finished: msg.finished,
        });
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
        if (!isReplayRef.current) {
          setRecord((r) => (r ? { ...r, turns: msg.turns } : r));
          const liveId = liveIdRef.current;
          if (liveId != null) {
            // The server persisted games/live_{id}.json before sending done;
            // run the same post-game analysis a saved replay gets.
            fetch(`/api/analyze/live_${liveId}.json`)
              .then((r) => (r.ok ? r.json() : null))
              .then((a) => {
                if (a && liveIdRef.current === liveId && !isReplayRef.current) setAnalysis(a);
              })
              .catch(() => {});
            refresh();
          }
        }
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
  }, [refresh]);

  const openPicker = () => {
    setPickerError('');
    setBuilderError('');
    setShowPicker(true);
    refresh();
  };

  const loadRoster = async () => {
    const payload = await fetch('/api/players').then((res) => res.json());
    const next: PlayerInfo[] = payload.players ?? [];
    setPlayers(next);
    setMemoryService(payload.memory_service ?? null);
    return next;
  };

  const createPlayer = async () => {
    setBuilderError('');
    const id = draft.id.trim();
    if (!id) {
      setBuilderError('Player ID is required.');
      return;
    }
    const temperature = Number(draft.temperature || 0);
    if (!Number.isFinite(temperature)) {
      setBuilderError('Temperature must be a number.');
      return;
    }
    let maxTokens: number | undefined;
    if (draft.max_tokens.trim()) {
      maxTokens = Number(draft.max_tokens);
      if (!Number.isInteger(maxTokens) || maxTokens <= 0) {
        setBuilderError('Max tokens must be a positive whole number.');
        return;
      }
    }
    const payload: Record<string, unknown> = {
      id,
      provider: draft.provider,
      model: draft.model.trim() || (draft.provider === 'Mock' ? 'mock' : ''),
      temperature,
    };
    if (draft.name.trim()) payload.name = draft.name.trim();
    if (draft.base_url.trim()) payload.base_url = draft.base_url.trim();
    if (draft.api_key.trim()) payload.api_key = draft.api_key.trim();
    if (draft.reasoning_effort) payload.reasoning_effort = draft.reasoning_effort;
    if (maxTokens != null) payload.max_tokens = maxTokens;
    if (draft.json_mode) payload.json_mode = true;
    if (draft.memory) {
      payload.memory = draft.memory_id.trim() || id;
      payload.memory_mode = draft.memory_mode;
    }
    setSavingPlayer(true);
    try {
      const response = await fetch('/api/players', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
      if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        setBuilderError(body.error ?? `could not save player (${response.status})`);
        return;
      }
      const { id: createdId } = await response.json().catch(() => ({ id }));
      const next = await loadRoster();
      const ids = next.map((player) => player.id);
      const nextAllied =
        pickedAllied && ids.includes(pickedAllied) ? pickedAllied : (createdId ?? id);
      let nextAxis =
        pickedAxis && ids.includes(pickedAxis) && pickedAxis !== nextAllied ? pickedAxis : '';
      if (!nextAxis) nextAxis = ids.find((playerId) => playerId !== nextAllied) ?? nextAllied;
      setPickedAllied(nextAllied);
      setPickedAxis(nextAxis);
      setDraft(emptyDraft);
      setBuilderOpen(false);
    } catch {
      setBuilderError('Could not reach the server to save the player.');
    } finally {
      setSavingPlayer(false);
    }
  };

  const removePlayer = async (id: string) => {
    if (!window.confirm(`Remove ${id} from the roster?`)) return;
    setPickerError('');
    try {
      const response = await fetch(`/api/players/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      });
      if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        setPickerError(body.error ?? `could not remove player (${response.status})`);
        return;
      }
      await loadRoster();
    } catch {
      setPickerError('Could not reach the server to remove the player.');
    }
  };

  const startGameWithPlayers = async () => {
    if (!pickedAllied || !pickedAxis || pickedAllied === pickedAxis) return;
    setPickerError('');
    const response = await fetch('/api/games', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ allied: pickedAllied, axis: pickedAxis }),
    });
    if (!response.ok) {
      const body = await response.json().catch(() => ({}));
      setPickerError(body.error ?? `could not start game (${response.status})`);
      return;
    }
    const { id } = await response.json();
    setMode(`live #${id}`);
    isReplayRef.current = false;
    liveIdRef.current = id;
    setLiveId(id);
    setControl(null);
    setAnalysis(null);
    setRecord(null);
    setBoard(null);
    setShowLog(true);
    setShowPicker(false);
    connect(`ws://${location.host}/ws/spectate/${id}`);
    refresh();
  };

  const spectate = (id: number) => {
    setMode(`live #${id}`);
    isReplayRef.current = false;
    liveIdRef.current = id;
    setLiveId(id);
    setControl(null);
    setAnalysis(null);
    setRecord(null);
    setBoard(null);
    setShowLog(true);
    connect(`ws://${location.host}/ws/spectate/${id}`);
  };

  const postControl = useCallback(
    async (action: 'play' | 'pause' | 'step', body?: object) => {
      if (liveId == null) return;
      await fetch(`/api/games/${liveId}/${action}`, {
        method: 'POST',
        headers: body ? { 'Content-Type': 'application/json' } : undefined,
        body: body ? JSON.stringify(body) : undefined,
      }).catch(() => {});
    },
    [liveId],
  );

  const replay = (file: string) => {
    setMode(`replay ${file}`);
    isReplayRef.current = true;
    liveIdRef.current = null;
    setLiveId(null);
    setControl(null);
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
        note: goal.note,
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

  const pickedAlliedPlayer = players.find((player) => player.id === pickedAllied) ?? null;
  const pickedAxisPlayer = players.find((player) => player.id === pickedAxis) ?? null;
  const canStart = Boolean(pickedAllied && pickedAxis && pickedAllied !== pickedAxis);
  const liveStatus =
    !isReplayRef.current && liveId != null && control
      ? control.finished
        ? 'finished'
        : control.running
          ? `playing · week ${control.turn} stage ${control.stage}`
          : control.waiting
            ? `waiting · week ${control.turn} stage ${control.stage}`
            : `paused · week ${control.turn} stage ${control.stage}`
      : null;

  if (wizardOpen) {
    return (
      <SetupWizard
        existingPlayerIds={players.map((player) => player.id)}
        onDone={async () => {
          await refresh();
          setWizardOpen(false);
        }}
        onCancel={() => setWizardOpen(false)}
      />
    );
  }

  return (
    <div className={theater ? 'app theater' : 'app'}>
      {showPicker && (
        <div className="modal-backdrop" onClick={() => setShowPicker(false)}>
          <div className="modal" onClick={(event) => event.stopPropagation()}>
            <div className="modal-head">
              <h2>Start new game</h2>
              <button
                className="btn modal-close"
                style={{ width: 'auto' }}
                onClick={() => setShowPicker(false)}
                aria-label="Close"
              >
                ×
              </button>
            </div>
            <p className="modal-sub">
              Full campaign: 111 weeks. The game starts paused — step a week, a stage or a
              single plan at a time, or press Play to run on.
            </p>
            {memoryService && !memoryService.reachable && (
              <p className="modal-warn">
                The memory service is not answering at {memoryService.url}; players with memory will play
                without recall.
              </p>
            )}
            <label className="player-pick">
              <span>Allied</span>
              <select value={pickedAllied} onChange={(event) => setPickedAllied(event.target.value)}>
                {players.length === 0 && <option value="">No players yet</option>}
                {players.map((player) => (
                  <option key={player.id} value={player.id}>
                    {player.name}
                  </option>
                ))}
              </select>
            </label>
            {pickedAlliedPlayer && (
              <div className="player-row">
                <p className="player-summary">{playerLine(pickedAlliedPlayer)}</p>
                <button
                  className="btn tiny"
                  type="button"
                  onClick={() => removePlayer(pickedAlliedPlayer.id)}
                  title="Remove from roster"
                >
                  Remove
                </button>
              </div>
            )}
            <label className="player-pick">
              <span>Axis</span>
              <select value={pickedAxis} onChange={(event) => setPickedAxis(event.target.value)}>
                {players.length === 0 && <option value="">No players yet</option>}
                {players.map((player) => (
                  <option key={player.id} value={player.id}>
                    {player.name}
                  </option>
                ))}
              </select>
            </label>
            {pickedAxisPlayer && (
              <div className="player-row">
                <p className="player-summary">{playerLine(pickedAxisPlayer)}</p>
                <button
                  className="btn tiny"
                  type="button"
                  onClick={() => removePlayer(pickedAxisPlayer.id)}
                  title="Remove from roster"
                >
                  Remove
                </button>
              </div>
            )}
            {pickedAllied && pickedAxis && pickedAllied === pickedAxis && (
              <p className="modal-warn">Pick two different players for the two sides.</p>
            )}
            <div className="builder-head">
              <button
                className="btn"
                type="button"
                onClick={() => {
                  setBuilderOpen((open) => !open);
                  setBuilderError('');
                }}
              >
                {builderOpen ? 'Close builder' : '＋ Construct a player'}
              </button>
              {players.length === 0 && (
                <span className="modal-sub">No players on this server yet — build one below.</span>
              )}
            </div>
            {(builderOpen || players.length === 0) && (
              <div className="player-builder">
                <div className="builder-grid">
                  <label className="builder-field">
                    <span>ID</span>
                    <input
                      value={draft.id}
                      onChange={(event) => setDraft({ ...draft, id: event.target.value })}
                      placeholder="glm-allied"
                    />
                  </label>
                  <label className="builder-field">
                    <span>Name</span>
                    <input
                      value={draft.name}
                      onChange={(event) => setDraft({ ...draft, name: event.target.value })}
                      placeholder="optional display name"
                    />
                  </label>
                  <label className="builder-field">
                    <span>Provider</span>
                    <select
                      value={draft.provider}
                      onChange={(event) => setDraft({ ...draft, provider: event.target.value })}
                    >
                      <option value="OpenAiCompatible">OpenAI-compatible</option>
                      <option value="OpenAi">OpenAI</option>
                      <option value="Anthropic">Anthropic</option>
                      <option value="Mock">Mock</option>
                    </select>
                  </label>
                  <label className="builder-field">
                    <span>Model</span>
                    <input
                      value={draft.model}
                      onChange={(event) => setDraft({ ...draft, model: event.target.value })}
                      placeholder={draft.provider === 'Mock' ? 'mock' : 'glm-5.3-flash'}
                    />
                  </label>
                  <label className="builder-field builder-wide">
                    <span>Base URL</span>
                    <input
                      value={draft.base_url}
                      onChange={(event) => setDraft({ ...draft, base_url: event.target.value })}
                      placeholder="https://opencode.ai/zen/go/v1"
                    />
                  </label>
                  <label className="builder-field builder-wide">
                    <span>API key</span>
                    <input
                      type="password"
                      autoComplete="off"
                      value={draft.api_key}
                      onChange={(event) => setDraft({ ...draft, api_key: event.target.value })}
                      placeholder="stored in this server's roster; never shown again"
                    />
                  </label>
                  <label className="builder-field">
                    <span>Reasoning effort</span>
                    <select
                      value={draft.reasoning_effort}
                      onChange={(event) =>
                        setDraft({ ...draft, reasoning_effort: event.target.value })
                      }
                    >
                      <option value="minimal">minimal</option>
                      <option value="low">low</option>
                      <option value="medium">medium</option>
                      <option value="high">high</option>
                      <option value="none">none</option>
                      <option value="">provider default</option>
                    </select>
                  </label>
                  <label className="builder-field">
                    <span>Temperature</span>
                    <input
                      type="number"
                      step="0.1"
                      value={draft.temperature}
                      onChange={(event) => setDraft({ ...draft, temperature: event.target.value })}
                    />
                  </label>
                  <label className="builder-field">
                    <span>Max tokens</span>
                    <input
                      type="number"
                      min="1"
                      value={draft.max_tokens}
                      onChange={(event) => setDraft({ ...draft, max_tokens: event.target.value })}
                      placeholder="optional"
                    />
                  </label>
                  <label className="builder-check">
                    <input
                      type="checkbox"
                      checked={draft.json_mode}
                      onChange={(event) => setDraft({ ...draft, json_mode: event.target.checked })}
                    />
                    <span>Request JSON mode</span>
                  </label>
                  <label className="builder-check">
                    <input
                      type="checkbox"
                      checked={draft.memory}
                      onChange={(event) => setDraft({ ...draft, memory: event.target.checked })}
                    />
                    <span>Remember its prior games in memory</span>
                  </label>
                  {draft.memory && (
                    <>
                      <label className="builder-field">
                        <span>Memory ID</span>
                        <input
                          value={draft.memory_id}
                          onChange={(event) =>
                            setDraft({ ...draft, memory_id: event.target.value })
                          }
                          placeholder={draft.id.trim() || 'same as player ID'}
                        />
                      </label>
                      <label className="builder-field">
                        <span>Memory mode</span>
                        <select
                          value={draft.memory_mode}
                          onChange={(event) =>
                            setDraft({ ...draft, memory_mode: event.target.value })
                          }
                        >
                          <option value="both">both (graph + transcript)</option>
                          <option value="graph">graph</option>
                          <option value="transcript">transcript</option>
                          <option value="off">off</option>
                        </select>
                      </label>
                    </>
                  )}
                </div>
                {builderError && <p className="modal-warn">{builderError}</p>}
                <div className="modal-actions">
                  <button
                    className="btn primary"
                    type="button"
                    disabled={savingPlayer}
                    onClick={createPlayer}
                  >
                    {savingPlayer ? 'Saving…' : 'Save player'}
                  </button>
                </div>
              </div>
            )}
            {pickerError && <p className="modal-warn">{pickerError}</p>}
            <div className="modal-actions">
              <button
                className="btn"
                style={{ width: 'auto' }}
                onClick={() => setShowPicker(false)}
              >
                Cancel
              </button>
              <button
                className="btn primary"
                style={{ width: 'auto' }}
                disabled={!canStart}
                onClick={startGameWithPlayers}
              >
                Start game
              </button>
            </div>
          </div>
        </div>
      )}
      <header className="header">
        <h1>Campaign for North Africa</h1>
        <span className="sub">AI BENCHMARK · SPECTATOR</span>
        <span className="spacer" />
        <button className="btn" style={{ width: 'auto' }} onClick={toggleTheater} title="Fullscreen spectate">
          {theater ? '⤢ Exit fullscreen' : '⛶ Fullscreen'}
        </button>
        <button className="btn" style={{ width: 'auto' }} onClick={() => setWizardOpen(true)}>
          Setup
        </button>
        <button className="btn primary" style={{ width: 'auto' }} onClick={openPicker}>
          ▶ Start new game
        </button>
      </header>

      <aside className="sidebar">
        {story && (
          <TurningPoints
            points={turningPoints}
            turn={week}
            onSeek={isReplayRef.current ? seekToTurn : undefined}
          />
        )}
        <Commentary
          commentator={commentator}
          turn={week}
          onSeek={isReplayRef.current ? seekToTurn : undefined}
        />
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
                {liveStatus && <span className="live-status">{liveStatus}</span>}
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
              {!isReplayRef.current && liveId != null && (
                <>
                  <select
                    className="step-size"
                    value={stepSize}
                    disabled={Boolean(control?.running) || Boolean(control?.finished)}
                    onChange={(event) => setStepSize(event.target.value as StepSize)}
                    aria-label="Step size"
                    title="What one Step advances"
                  >
                    <option value="week">Step: week</option>
                    <option value="stage">Step: stage</option>
                    <option value="decision">Step: decision</option>
                  </select>
                  <button
                    className="btn"
                    style={{ width: 'auto', padding: '2px 10px' }}
                    disabled={!control?.waiting || Boolean(control?.finished)}
                    onClick={() => postControl('step', { size: stepSize })}
                    title="Run one step and pause again"
                  >
                    ⏭ Step
                  </button>
                  {control?.running ? (
                    <button
                      className="btn"
                      style={{ width: 'auto', padding: '2px 10px' }}
                      onClick={() => postControl('pause')}
                    >
                      ⏸ Pause
                    </button>
                  ) : (
                    <button
                      className="btn"
                      style={{ width: 'auto', padding: '2px 10px' }}
                      disabled={!control || Boolean(control.finished)}
                      onClick={() => postControl('play')}
                    >
                      ▶ Play
                    </button>
                  )}
                </>
              )}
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
