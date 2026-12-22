// Ratings worked out from the saved games, by the bench's own rule: everyone
// starts at 1500 and K is 32.
import type { ReplayRow, Seat } from './data';
import type { SeatUsage } from './types';
import { totalTokens } from './usage.ts';

export const START_RATING = 1500;
const K = 32;

export interface Standing {
  name: string;
  model: string | null;
  memory: string;
  /** Rating before the first game, then after each one. */
  history: number[];
  rating: number;
  games: number;
  won: number;
  drawn: number;
  lost: number;
  illegal: number;
  used: Used;
}

/** Totals over the games that counted what the players used. */
export interface Used {
  games: number;
  tokens: number;
  /** Requests to the model. */
  agentTurns: number;
  modelMs: number;
  /** Over `pricedGames` only. */
  costUsd: number;
  pricedGames: number;
  estimated: boolean;
  /** Some calls came back without a token count. */
  partial: boolean;
}

function addUsage(used: Used, u: SeatUsage | null | undefined): void {
  if (!u?.agentTurns) return;
  used.games += 1;
  used.tokens += totalTokens(u);
  used.agentTurns += u.agentTurns;
  used.modelMs += u.modelMs;
  used.partial ||= u.uncounted > 0;
  if (u.costUsd == null) return;
  used.pricedGames += 1;
  used.costUsd += u.costUsd;
  used.estimated ||= u.estimated;
}

/** Memory as drawn on a counter, in a 54 by 36 box. */
export const MEMORY: Record<string, { label: string; glyph: string }> = {
  off: { label: 'No memory', glyph: 'M0 0' },
  transcript: { label: 'Transcript', glyph: 'M10 13H44M10 23H44' },
  graph: { label: 'Graph', glyph: 'M2 2L52 34M52 2L2 34' },
  both: { label: 'Graph and transcript', glyph: 'M2 2L52 34M52 2L2 34M2 18H52' },
};
export const MEMORY_MODES = ['off', 'transcript', 'graph', 'both'];

export const memoryMode = (memory: string | null | undefined): string => (memory && memory in MEMORY ? memory : 'off');

/** "graph memory", or "no memory". */
export function memoryPhrase(mode: string): string {
  const label = MEMORY[memoryMode(mode)].label.toLowerCase();
  return memoryMode(mode) === 'off' ? label : `${label} memory`;
}

/** Everyone who has finished a game, best first. Rows must be oldest first. */
export function rankPlayers(rows: ReplayRow[]): Standing[] {
  const players = new Map<string, Standing>();
  const enter = (seat: Seat): Standing => {
    let p = players.get(seat.name);
    if (!p) {
      p = { name: seat.name, model: null, memory: 'off', history: [START_RATING], rating: START_RATING, games: 0, won: 0, drawn: 0, lost: 0, illegal: 0, used: { games: 0, tokens: 0, agentTurns: 0, modelMs: 0, costUsd: 0, pricedGames: 0, estimated: false, partial: false } };
      players.set(seat.name, p);
    }
    p.model = seat.model ?? p.model;
    p.memory = memoryMode(seat.memory);
    return p;
  };
  for (const row of rows) {
    // A player against itself says nothing about either.
    if (row.axis.name === row.allied.name) continue;
    const axis = enter(row.axis);
    const allied = enter(row.allied);
    addUsage(axis.used, row.axis.usage);
    addUsage(allied.used, row.allied.usage);
    const score = row.winner === 'Axis' ? 1 : row.winner === 'Allied' ? 0 : 0.5;
    const change = K * (score - 1 / (1 + 10 ** ((allied.rating - axis.rating) / 400)));
    for (const [p, delta, points, illegal] of [
      [axis, change, score, row.illegal_axis],
      [allied, -change, 1 - score, row.illegal_allied],
    ] as const) {
      p.rating += delta;
      p.history.push(p.rating);
      p.games += 1;
      p.illegal += illegal;
      if (points === 1) p.won += 1;
      else if (points === 0) p.lost += 1;
      else p.drawn += 1;
    }
  }
  return [...players.values()].sort((a, b) => b.rating - a.rating || a.name.localeCompare(b.name));
}
