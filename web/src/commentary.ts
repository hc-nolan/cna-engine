// The commentator: one paragraph per week, from the week's own numbers.
//
// A broadcast needs someone saying what just happened, and the state knows it:
// objective changes, losses, the orders each side gave, and how long a goal has
// gone unchanged. This is deliberately deterministic — the same record always
// narrates the same way, a reader can check any sentence against the log, and no
// model has to answer while the replay runs. Narration over facts, not narration
// instead of them.

import type { Control, Goal, Story, Week } from './story.ts';
import { refusalReason } from './story.ts';

const SIDES = ['Allied', 'Axis'] as const;

const ORDINALS = [
  'first', 'second', 'third', 'fourth', 'fifth', 'sixth', 'seventh', 'eighth', 'ninth', 'tenth',
  'eleventh', 'twelfth', 'thirteenth', 'fourteenth', 'fifteenth', 'sixteenth', 'seventeenth',
  'eighteenth', 'nineteenth', 'twentieth',
];

/** "ninth" for 9, "twenty-first" for 21 — read aloud, not printed. */
export function ordinal(n: number): string {
  if (n <= 20) return ORDINALS[n - 1];
  const tens: Record<number, string> = {
    20: 'twenty', 30: 'thirty', 40: 'forty', 50: 'fifty', 60: 'sixty', 70: 'seventy', 80: 'eighty', 90: 'ninety',
  };
  const tensOrdinal: Record<number, string> = {
    20: 'twentieth', 30: 'thirtieth', 40: 'fortieth', 50: 'fiftieth', 60: 'sixtieth',
    70: 'seventieth', 80: 'eightieth', 90: 'ninetieth',
  };
  if (n < 100 && tens[n - (n % 10)]) {
    const rest = n % 10;
    return rest ? `${tens[n - rest]}-${ORDINALS[rest - 1]}` : tensOrdinal[n];
  }
  const teens = n % 100 >= 11 && n % 100 <= 13;
  const suffix = teens ? 'th' : ({ 1: 'st', 2: 'nd', 3: 'rd' }[n % 10] ?? 'th');
  return `${n}${suffix}`;
}

const plural = (n: number, one: string, many?: string): string => `${n} ${n === 1 ? one : many ?? `${one}s`}`;
const tons = (n: number): string => `${n.toLocaleString('en-US')} tons`;

/** The reasons a run of refusals shares, in English, most common first. */
function refusalReasons(refused: { code: string }[]): [string, number][] {
  const counts = new Map<string, number>();
  for (const entry of refused) {
    const reason = refusalReason(entry.code);
    counts.set(reason, (counts.get(reason) ?? 0) + 1);
  }
  return [...counts.entries()].sort((a, b) => b[1] - a[1]);
}

export interface ObjectiveChange {
  name: string;
  from: 'Allied' | 'Axis' | null;
  to: 'Allied' | 'Axis' | null;
  contested: boolean;
  /** Both sides stood on the hex last week, so `from` is null but not unheld. */
  wasContested: boolean;
}

/** Objectives that changed hands between two weeks. */
export function objectiveChanges(before: Control, after: Control): ObjectiveChange[] {
  const holder = (control: Control, name: string): 'Allied' | 'Axis' | null =>
    control.Allied.includes(name) ? 'Allied' : control.Axis.includes(name) ? 'Axis' : null;
  const names = new Set([
    ...after.Allied, ...after.Axis, ...after.contested,
    ...before.Allied, ...before.Axis, ...before.contested,
  ]);
  const changes: ObjectiveChange[] = [];
  for (const name of names) {
    const from = holder(before, name);
    const to = holder(after, name);
    const contested = after.contested.includes(name);
    const wasContested = before.contested.includes(name);
    if (from !== to || contested !== wasContested) {
      changes.push({ name, from, to, contested, wasContested });
    }
  }
  // A hex that changed hands is the headline; an opening claim is not a capture.
  return changes.sort(
    (a, b) => Number(Boolean(b.from && b.to)) - Number(Boolean(a.from && a.to)),
  );
}

/** The goal a side has left alone longest: the standing-plan tell. */
export function longestStandingGoal(week: Week, side: string): Goal | null {
  let best: Goal | null = null;
  for (const goal of week.goals ?? []) {
    if (goal.side !== side) continue;
    if (!best || goal.weeksUnchanged > best.weeksUnchanged) best = goal;
  }
  return best && best.weeksUnchanged >= 2 ? best : null;
}

export interface WeekCommentary {
  turn: number;
  headline: string;
  lines: string[];
  change: ObjectiveChange[];
}

export interface Commentator {
  weeks: WeekCommentary[];
  /** The commentary for one week, or the last one when the turn is past the end. */
  forWeek(turn: number): WeekCommentary | null;
}

/**
 * Build the commentator. `story` is `buildStory(record, scene)`; nothing else is
 * read, so a test can hand it a two-week record and check the sentence.
 */
export function createCommentator(story: Story): Commentator {
  const weeks = story.weeks.map((week, index) => {
    // Week 1 is measured against the board the game opened on, not against an
    // empty one: otherwise every garrisoned objective reads as a capture.
    const before: Week =
      index > 0
        ? story.weeks[index - 1]
        : ({ objectives: story.opening ?? { Allied: [], Axis: [], contested: [], unheld: [] }, sides: {} } as unknown as Week);
    const change = objectiveChanges(before.objectives, week.objectives);
    const lines: string[] = [];
    const headline = headlineFor(week, before, change);
    for (const take of change) {
      if (take.to) {
        lines.push(
          `${take.to} take ${take.name}` +
            (take.from ? ` from ${take.from}` : take.wasContested ? ' from a contested hex' : '') +
            '.',
        );
      }
      else if (take.contested) lines.push(`${take.name} is contested — both sides stand on it.`);
      else if (take.from) lines.push(`${take.name} is left unheld — ${take.from} pulled out.`);
    }
    for (const loss of week.losses) {
      lines.push(`${loss.side ?? 'A unit'} lose ${loss.name ?? `unit ${loss.unit}`}.`);
    }
    // Two fights and a count of the rest: a commentary line per attack would be
    // the log again, in prose.
    for (const attack of week.attacks.slice(0, 2)) {
      lines.push(
        `${attack.attacker ?? 'A unit'} attacks ${attack.defender ?? 'a defender'}` +
          `${attack.odds ? ` at ${attack.odds}` : ''}: losses ${attack.losses[0]}/${attack.losses[1]}.`,
      );
    }
    if (week.attacks.length > 2) lines.push(`${week.attacks.length - 2} more attack${week.attacks.length > 3 ? 's' : ''}.`);
    if (week.convoy) lines.push(`The Axis convoy lands ${tons(week.convoy)}.`);
    for (const side of SIDES) {
      const numbers = week.sides[side];
      if (!numbers?.refusals) continue;
      const reasons = refusalReasons(numbers.refused);
      const [reason, count] = reasons[0];
      lines.push(
        `${side}: ${plural(numbers.refusals, 'order')} refused — ` +
          (count === numbers.refusals
            ? `${numbers.refusals === 1 ? 'because' : 'all because'} ${reason}`
            : `${count} of them because ${reason}${reasons.length > 1 ? `; ${reasons.length - 1} other reason${reasons.length > 2 ? 's' : ''}` : ''}`) +
          '.',
      );
    }
    for (const side of SIDES) {
      const goal = longestStandingGoal(week, side);
      if (!goal) continue;
      // The headline already names the longest-standing plan; repeating it under
      // itself is the difference between a broadcast and a log.
      if (headline.includes(side) && headline.includes('same goal')) continue;
      // "re-declare ... for the ninth week running" is only true when this week's
      // orders named that hex again. A goal nobody has re-ordered is stale, and
      // saying so is a different — and checkable — sentence.
      const redeclared = goal.last === week.turn;
      // A declared plan is state, so it is "held"; an inferred goal is a guess
      // about intent, and the sentence says which one it is.
      if (goal.declared) {
        lines.push(
          `${side} hold the plan at ${goal.label} for the ${ordinal(goal.weeksUnchanged)} week` +
            `${redeclared ? ', restated this week' : ''}.`,
        );
      } else {
        lines.push(
          redeclared
            ? `${side} re-declare the same goal at ${goal.label} for the ${ordinal(goal.weeksUnchanged)} week running` +
              `${goal.refused ? ', and it is still refused' : ''}.`
            : `${side} still have not re-ordered the goal at ${goal.label}, unchanged since week ${goal.since}.`,
        );
      }
    }
    if (lines.length === 0) lines.push(quietLine(week, before));
    return { turn: week.turn, headline, lines, change };
  });

  return {
    weeks,
    forWeek(turn: number): WeekCommentary | null {
      return weeks[Math.min(weeks.length - 1, Math.max(0, turn - 1))] ?? null;
    },
  };
}

/** One line that says what a viewer would otherwise have to count. */
function headlineFor(week: Week, before: Week, change: ObjectiveChange[]): string {
  if (change.some((take) => take.to)) {
    const take = change.find((entry) => entry.to)!;
    return `${take.to} take ${take.name}`;
  }
  if (change.some((take) => take.contested)) return `${change.find((take) => take.contested)!.name} contested`;
  if (week.losses.length) return `${week.losses[0].side ?? 'A side'} lose ${week.losses[0].name ?? 'a unit'}`;
  if (week.attacks.length) {
    const attack = week.attacks[0];
    return `${attack.attacker ?? 'A unit'} attacks ${attack.defender ?? 'a defender'}`;
  }
  const refused = SIDES.reduce((sum, side) => sum + (week.sides[side]?.refusals ?? 0), 0);
  if (refused >= 5) return `${refused} orders refused`;
  const standing = SIDES.map((side) => longestStandingGoal(week, side)).find(Boolean);
  if (standing && standing.weeksUnchanged >= 6) {
    return `${standing.side} hold the same goal for ${ordinal(standing.weeksUnchanged)} week`;
  }
  if (before.sides?.Allied && week.sides.Allied.strength > before.sides.Allied.strength) return 'Reinforcements land';
  if (week.convoy >= 20000) return `Convoy crisis: ${tons(week.convoy)}`;
  // A pass token can be filler inside a busy plan (agents emit several beside
  // moves), so it is not a measure of whether anything happened. Moves, attacks
  // and declared plans are.
  const orders = SIDES.reduce(
    (sum, side) =>
      sum + (week.sides[side]?.moves ?? 0) + (week.sides[side]?.attacks ?? 0) + (week.sides[side]?.plans ?? 0),
    0,
  );
  return orders > 0 ? `Quiet week: ${plural(orders, 'order')}` : 'Quiet week: no orders';
}

function quietLine(week: Week, before: Week): string {
  const orders = SIDES.reduce((sum, side) => sum + (week.sides[side]?.plans ?? 0), 0);
  const moves = SIDES.reduce((sum, side) => sum + (week.sides[side]?.moves ?? 0), 0);
  const passes = SIDES.reduce((sum, side) => sum + (week.sides[side]?.passes ?? 0), 0);
  const strength = SIDES.map((side) => week.sides[side]?.strength ?? 0);
  const was = SIDES.map((side) => before.sides?.[side]?.strength ?? 0);
  const delta = strength[0] + strength[1] - (was[0] + was[1]);
  const supply = SIDES.map((side) => week.sides[side]).filter(Boolean);
  const starving = supply.reduce((sum, numbers) => sum + numbers.outOfSupply, 0);
  const parts = [
    `${plural(orders, 'plan')} written, ${plural(moves, 'move')}` +
      (passes > 0 ? `, ${plural(passes, 'pass')}` : ''),
  ];
  if (delta) parts.push(`${delta > 0 ? '+' : ''}${delta} strength`);
  if (starving) parts.push(`${plural(starving, 'unit')} out of supply`);
  parts.push('no attacks, nothing changes hands');
  return `${parts.join(', ')}.`;
}
