// Where the game turned, ranked by consequence rather than by clock.
//
// The event feed is a firehose: a hundred supply rows bury the week an objective
// changed hands. This module reads the same cut of the record (`buildStory`) and
// pulls the handful of moments a viewer would call decisive — objectives changing
// hands, units destroyed, attacks resolved, a refusal pattern repeating, a heavy
// convoy landing — then ranks them so the most consequential is first. Nothing
// here is narrative invention: every point is a fact the record already carries.

import type { Side } from './types.ts';
import type { Story } from './story.ts';
import { refusalReason } from './story.ts';
import { objectiveChanges } from './commentary.ts';

const SIDES: Side[] = ['Allied', 'Axis'];

export type TurningKind = 'objective' | 'loss' | 'attack' | 'refusal' | 'convoy';

export interface TurningPoint {
  id: string;
  turn: number;
  kind: TurningKind;
  /** Higher means more consequential; the list is sorted by this, then by week. */
  weight: number;
  title: string;
  detail: string;
}

const plural = (n: number, one: string, many?: string): string => `${n} ${n === 1 ? one : many ?? `${one}s`}`;

interface RefusalRun {
  side: Side;
  code: string;
  start: number;
  end: number;
  weeks: number;
  total: number;
  codeCount: number;
}

/**
 * Maximal weeks where a side's most common refusal repeats: at least three
 * refusals of one reason in a week, or a refusal that carries on an active run.
 * One bad order is noise; the same refusal every week is the tell that a model
 * is stuck, and this is the shape that makes it visible. A single such week is
 * only kept once it reaches five refusals (see `buildTurningPoints`).
 */
function refusalRuns(story: Story): RefusalRun[] {
  const runs: RefusalRun[] = [];
  const active: Partial<Record<Side, RefusalRun>> = {};
  for (const week of story.weeks) {
    for (const side of SIDES) {
      const refused = week.sides[side]?.refused ?? [];
      const counts = new Map<string, number>();
      for (const refusal of refused) {
        counts.set(refusal.code, (counts.get(refusal.code) ?? 0) + 1);
      }
      const top = [...counts.entries()].sort((a, b) => b[1] - a[1])[0];
      const current = active[side];
      // An active run continues on its own code even when another code ties it
      // or outnumbers it in one week: a tie must not silently end the pattern.
      let code: string | null = null;
      let count = 0;
      if (current) {
        const continuing = counts.get(current.code) ?? 0;
        if (continuing >= 1) {
          code = current.code;
          count = continuing;
        }
      }
      if (code == null && top && top[1] >= 3) {
        code = top[0];
        count = top[1];
      }
      if (code != null) {
        if (current && current.code === code && current.end === week.turn - 1) {
          current.end = week.turn;
          current.weeks += 1;
          current.total += refused.length;
          current.codeCount += count;
        } else {
          if (current) runs.push(current);
          active[side] = {
            side,
            code,
            start: week.turn,
            end: week.turn,
            weeks: 1,
            total: refused.length,
            codeCount: count,
          };
        }
      } else if (current) {
        runs.push(current);
        delete active[side];
      }
    }
  }
  for (const side of SIDES) {
    const current = active[side];
    if (current) runs.push(current);
  }
  return runs;
}

/** The consequence score for one attack: a resolved fight, worse with losses. */
function attackWeight(losses: [number, number]): number {
  return 55 + (losses[0] + losses[1]) * 6;
}

/**
 * Every turning point in a finished cut, ranked (most consequential first,
 * earlier week breaking ties). Callers filter by the playhead's week so a replay
 * does not spoil what has not been watched yet.
 */
export function buildTurningPoints(story: Story): TurningPoint[] {
  const points: Omit<TurningPoint, 'id'>[] = [];

  for (const week of story.weeks) {
    const index = week.turn - 1;
    const before =
      index > 0
        ? story.weeks[index - 1].objectives
        : story.opening;
    for (const change of objectiveChanges(before, week.objectives)) {
      if (change.from && change.to) {
        points.push({
          turn: week.turn,
          kind: 'objective',
          weight: 120,
          title: `${change.to} take ${change.name} from ${change.from}`,
          detail: 'The objective changes hands.',
        });
      } else if (change.to) {
        points.push({
          turn: week.turn,
          kind: 'objective',
          weight: change.wasContested ? 105 : 100,
          title: `${change.to} take ${change.name}`,
          detail: change.wasContested ? 'Previously contested.' : 'Previously unheld.',
        });
      } else if (change.contested) {
        points.push({
          turn: week.turn,
          kind: 'objective',
          weight: 95,
          title: `${change.name} is contested`,
          detail: 'Both sides stand on the hex.',
        });
      } else if (change.from) {
        points.push({
          turn: week.turn,
          kind: 'objective',
          weight: 78,
          title: `${change.from} pull out of ${change.name}`,
          detail: 'The objective is left unheld.',
        });
      }
    }

    for (const loss of week.losses) {
      points.push({
        turn: week.turn,
        kind: 'loss',
        weight: 85,
        title: `${loss.side ?? 'A unit'} lose ${loss.name ?? `unit ${loss.unit ?? '?'}`}`,
        detail: '',
      });
    }

    for (const attack of week.attacks) {
      points.push({
        turn: week.turn,
        kind: 'attack',
        weight: attackWeight(attack.losses),
        title:
          `${attack.attacker ?? 'A unit'} attacks ${attack.defender ?? 'a defender'}` +
          (attack.odds ? ` at ${attack.odds}` : ''),
        detail:
          `Losses ${attack.losses[0]}/${attack.losses[1]}` +
          (attack.result ? `, result ${attack.result}.` : '.'),
      });
    }

    if (week.convoy >= 30_000) {
      points.push({
        turn: week.turn,
        kind: 'convoy',
        weight: 30 + Math.min(15, Math.floor(week.convoy / 4000)),
        title: `Heavy convoy: ${week.convoy.toLocaleString('en-US')} tons`,
        detail: '',
      });
    }
  }

  for (const run of refusalRuns(story)) {
    if (run.weeks < 2 && run.codeCount < 5) continue;
    const reason = refusalReason(run.code);
    points.push({
      turn: run.end,
      kind: 'refusal',
      weight: 45 + Math.min(35, run.total),
      title:
        run.weeks > 1
          ? `${run.side}: ${plural(run.total, 'order')} refused over ${plural(run.weeks, 'week')}`
          : `${run.side}: ${plural(run.total, 'order')} refused`,
      detail:
        run.codeCount === run.total
          ? run.total === 1
            ? `Because ${reason}.`
            : `All ${run.total} because ${reason}.`
          : `${run.codeCount} of ${run.total} because ${reason}.`,
    });
  }

  return points
    .sort((a, b) => b.weight - a.weight || a.turn - b.turn || a.title.localeCompare(b.title))
    .map((point, index) => ({ ...point, id: `${point.kind}-${point.turn}-${index}` }));
}

/**
 * The turning points a viewer has reached, ranked by consequence, capped at
 * `limit` with at most `perKind` of one kind so a game with a dozen destroyed
 * units does not push every capture and broken attack out of the panel.
 */
export function turningPointsUpTo(
  points: TurningPoint[],
  turn: number,
  limit = 8,
  perKind = 3,
): TurningPoint[] {
  const visible = points.filter((point) => point.turn <= turn);
  const shown: TurningPoint[] = [];
  const counts = new Map<TurningKind, number>();
  for (const point of visible) {
    if (shown.length >= limit) break;
    const used = counts.get(point.kind) ?? 0;
    if (used >= perKind) continue;
    shown.push(point);
    counts.set(point.kind, used + 1);
  }
  if (shown.length < limit) {
    for (const point of visible) {
      if (shown.length >= limit) break;
      if (!shown.includes(point)) shown.push(point);
    }
  }
  return shown;
}
