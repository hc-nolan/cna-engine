import assert from 'node:assert/strict';
import test from 'node:test';

import { buildStory, objectiveControl, placeNames, refusalReason, splitError, weeksUpTo } from '../src/story.ts';
import type { RecordFile, Scene } from '../src/story.ts';
import { createCommentator, objectiveChanges, ordinal } from '../src/commentary.ts';
import { buildTurningPoints, turningPointsUpTo } from '../src/turning-points.ts';
import type { TurningPoint } from '../src/turning-points.ts';

/**
 * The broadcast's numbers, checked against a record small enough to read. Same
 * rule as the commentary it feeds: every sentence has to be traceable to the log,
 * so the fixture is the log.
 */

const hex = (q: number, r: number) => ({ q, r });

function scene(): Scene {
  return {
    horizon: 3,
    // Names live on the map's hexes, the way the engine ships them.
    map: {
      hexes: [
        { hex: hex(0, 0), terrain: 'Desert' as never },
        { hex: hex(1, 0), terrain: 'Desert' as never, name: 'Ain' },
        { hex: hex(2, 0), terrain: 'Desert' as never, name: 'Barda' },
        { hex: hex(3, 0), terrain: 'Desert' as never },
      ],
    },
    objectives: [hex(1, 0), hex(2, 0)],
    depots: [{ hex: hex(0, 0), name: 'Depot 7', side: 'Allied', capacity: 100 }],
    units: [
      { id: 1, name: '7th Armoured', side: 'Allied', strength: 5, kind: 'Armour', hex: hex(0, 0) },
      { id: 2, name: 'Panzer 2', side: 'Axis', strength: 4, kind: 'Armour', hex: hex(3, 0) },
    ] as never,
  };
}

function record(): RecordFile {
  return {
    turns: 3,
    horizon: 3,
    winner: 'Allied',
    decisions: [
      {
        turn: 1,
        side: 'Allied',
        accepted: [{ type: 'move', unit: 1, path: [hex(0, 0), hex(1, 0)] }],
        ended_turn: true,
      },
      {
        turn: 1,
        side: 'Axis',
        accepted: [{ type: 'move', unit: 2, path: [hex(3, 0), hex(3, 0)] }],
        rejected: [{ action: { type: 'move', unit: 2 }, error: 'OutOfFuel: needs 40 CP, has 10' }],
        ended_turn: true,
      },
      // The same order, a second week running: the plan's age is the sentence.
      {
        turn: 2,
        side: 'Allied',
        accepted: [{ type: 'move', unit: 1, path: [hex(1, 0), hex(1, 0)] }],
        ended_turn: true,
      },
      { turn: 2, side: 'Axis', ended_turn: true },
    ],
    events: [
      { type: 'move', turn: 1, unit: 1, from: hex(0, 0), to: hex(1, 0) },
      { type: 'supply', turn: 1, unit: 1, name: '7th Armoured', status: 'InSupply' },
      { type: 'supply', turn: 1, unit: 2, name: 'Panzer 2', status: 'OutOfSupply' },
      { type: 'convoy', turn: 1, tons: 21_000 },
      {
        type: 'attack',
        turn: 2,
        attacker: 1,
        defender: 2,
        odds_numerator: 3,
        odds_denominator: 1,
        attacker_losses: 1,
        defender_losses: 2,
        result: 'AR',
      },
      { type: 'elimination', turn: 2, unit: 2, name: 'Panzer 2', side: 'Axis' },
    ],
  };
}

test('the error split keeps the engine code and its numbers apart', () => {
  assert.deepEqual(splitError('OutOfFuel: needs 40 CP, has 10'), {
    code: 'OutOfFuel',
    detail: 'needs 40 CP, has 10',
  });
  assert.deepEqual(splitError('Refused'), { code: 'Refused', detail: '' });
  assert.equal(refusalReason('OutOfFuel'), 'the unit was out of fuel');
  assert.equal(refusalReason('SomethingNew'), 'the rules refused it');
});

test('place names come from the map, the depots and named objectives', () => {
  const names = placeNames(scene());
  assert.equal(names.get('1,0'), 'Ain');
  assert.equal(names.get('0,0'), 'Depot 7');
});

test('objective control names who holds what, and calls a shared hex contested', () => {
  const story = buildStory(record(), scene());
  const week1 = story.weeks[0];
  assert.deepEqual(week1.objectives.Allied, ['Ain']);
  assert.deepEqual(week1.objectives.Axis, []);
  assert.deepEqual(week1.objectives.unheld, ['Barda']);
  // The opening board knows what was already garrisoned: a unit standing on an
  // objective at week 0 is not a week-1 capture.
  assert.deepEqual(story.opening.unheld, ['Ain', 'Barda']);

  const contestedScene = scene();
  contestedScene.units = [
    { id: 1, name: 'Allied', side: 'Allied', strength: 5, kind: 'Armour', hex: hex(1, 0) },
    { id: 2, name: 'Axis', side: 'Axis', strength: 5, kind: 'Armour', hex: hex(1, 0) },
  ] as never;
  const units = new Map([
    [1, { id: 1, name: 'Allied', side: 'Allied' as const, strength: 5, kind: 'Armour', hex: hex(1, 0), supply: 'InSupply' }],
    [2, { id: 2, name: 'Axis', side: 'Axis' as const, strength: 5, kind: 'Armour', hex: hex(1, 0), supply: 'InSupply' }],
  ]);
  assert.deepEqual(objectiveControl(contestedScene, units, placeNames(contestedScene)).contested, ['Ain']);
});

test('a week carries strength, supply, orders and refusals from the record', () => {
  const week = buildStory(record(), scene()).weeks[0];
  assert.equal(week.sides.Allied.strength, 5);
  assert.equal(week.sides.Allied.moves, 1);
  assert.equal(week.sides.Allied.inSupply, 1);
  assert.equal(week.sides.Axis.outOfSupply, 1);
  assert.equal(week.sides.Axis.refusals, 1);
  assert.equal(week.sides.Axis.refused[0].code, 'OutOfFuel');
  assert.equal(week.convoy, 21_000);
  assert.equal(week.attacks.length, 0);
});

test('goals are the last ordered destination, kept while the unit lives', () => {
  const story = buildStory(record(), scene());
  const goalOf = (turn: number) => story.weeks[turn - 1].goals.find((goal) => goal.unit === 1);
  assert.equal(goalOf(1)?.label, 'Ain');
  assert.equal(goalOf(1)?.weeksUnchanged, 1);
  // Nothing re-ordered it, so the plan stands — and says so, with its age.
  assert.equal(goalOf(2)?.weeksUnchanged, 2);
  assert.equal(goalOf(3)?.weeksUnchanged, 3);
  // A unit that is gone has no standing plan.
  assert.equal(story.weeks[2].goals.some((goal) => goal.unit === 2), false);
});

test('a declared plan outranks the destination of the last order', () => {
  // Nothing the harness calls `SetPlan` today, but the engine has it, so the
  // broadcast has to prefer state over inference when it is there.
  const withPlan: RecordFile = {
    turns: 3,
    horizon: 3,
    decisions: [
      {
        turn: 1,
        side: 'Allied',
        accepted: [
          {
            type: 'plan',
            unit: 1,
            goal: hex(2, 0),
            note: 'Barda, then hold the coast road',
          },
        ],
        ended_turn: true,
      },
      // A move elsewhere does not replace a declared plan: the plan is state.
      {
        turn: 2,
        side: 'Allied',
        accepted: [{ type: 'move', unit: 1, path: [hex(1, 0), hex(1, 0)] }],
        ended_turn: true,
      },
    ],
    events: [{ type: 'move', turn: 1, unit: 1, from: hex(0, 0), to: hex(1, 0) }],
  };
  const story = buildStory(withPlan, scene());
  const week2 = story.weeks[1].goals.find((goal) => goal.unit === 1)!;
  assert.equal(week2.label, 'Barda');
  assert.equal(week2.note, 'Barda, then hold the coast road');
  assert.equal(week2.declared, true);
  assert.equal(week2.weeksUnchanged, 2);
  // The move's destination would have been Ain; the plan is still Barda.
  assert.notEqual(week2.hex, '1,0');
});

test('combat losses come off the strength the scoreboard prints', () => {
  const story = buildStory(record(), scene());
  // Week 2's attack logged attacker_losses 1, defender_losses 2 (and the defender
  // is then eliminated), so the surviving attacker prints 4, not its opening 5.
  assert.equal(story.weeks[1].sides.Allied.strength, 4);
  assert.equal(story.weeks[1].sides.Axis.strength, 0);
});

test('a refusal is narrated by the code the record carries', () => {
  // InvalidTarget covers three different mistakes, so the sentence must not
  // assert one of them; a code the map does not know falls back, and the engine's
  // own detail rides along.
  assert.equal(refusalReason('InvalidTarget'), 'the target was not a valid one');
  assert.equal(refusalReason('Blocked'), 'the unit was boxed in by units or terrain');
  assert.equal(refusalReason('NotControlled'), 'the unit was not under that player’s control');
  const refused: RecordFile = {
    turns: 1,
    horizon: 3,
    decisions: [
      {
        turn: 1,
        side: 'Axis',
        rejected: [{ action: { type: 'move', unit: 2 }, error: 'OutOfFuel: needs 40 CP, has 10', code: 'OutOfFuel' }],
        ended_turn: true,
      },
    ],
  };
  const week = buildStory(refused, scene()).weeks[0];
  // The record's `code` wins over the string, which is what the player was shown.
  assert.equal(week.sides.Axis.refused[0].code, 'OutOfFuel');
  const narrator = createCommentator(buildStory(refused, scene()));
  assert.ok(
    narrator.forWeek(1)!.lines.includes('Axis: 1 order refused — because the unit was out of fuel.'),
    narrator.forWeek(1)!.lines.join('\n'),
  );
});

test('the commentary is arithmetic over the week it narrates', () => {
  const story = buildStory(record(), scene());
  const narrator = createCommentator(story);
  const week1 = narrator.forWeek(1)!;
  assert.equal(week1.headline, 'Allied take Ain');
  assert.ok(week1.lines.includes('Allied take Ain.'));
  assert.ok(
    week1.lines.includes('Axis: 1 order refused — because the unit was out of fuel.'),
    week1.lines.join('\n'),
  );
  assert.ok(week1.lines.includes('The Axis convoy lands 21,000 tons.'));
  // A plan one week old is not "standing" yet: saying so would be noise.
  assert.equal(week1.lines.some((line) => line.includes('goal at Ain')), false);

  const week2 = narrator.forWeek(2)!;
  assert.equal(week2.headline, 'Axis lose Panzer 2');
  assert.ok(week2.lines.includes('7th Armoured attacks Panzer 2 at 3:1: losses 1/2.'));
  // Re-ordered this week, so the plan is declared again — and its age is said.
  assert.ok(
    week2.lines.includes('Allied re-declare the same goal at Ain for the second week running.'),
    week2.lines.join('\n'),
  );

  const week3 = narrator.forWeek(3)!;
  assert.equal(week3.headline, 'Quiet week: no orders');
  assert.ok(week3.lines.some((line) => line.includes('still have not re-ordered the goal at Ain')));

  // Past the end of the record the last week stands, rather than nothing.
  assert.equal(narrator.forWeek(9)!.turn, 3);
});

test('objective changes put a hex that changed hands above an opening claim', () => {
  const before = { Allied: [], Axis: [], contested: [], unheld: ['Ain', 'Barda'] };
  const after = { Allied: ['Ain'], Axis: ['Barda'], contested: [], unheld: [] };
  const changes = objectiveChanges(before, after);
  assert.deepEqual(
    changes.map((change) => [change.name, change.from, change.to]),
    [
      ['Ain', null, 'Allied'],
      ['Barda', null, 'Axis'],
    ],
  );
});

test('plans and passes are counted as actions, not decision batches', () => {
  const withPlans: RecordFile = {
    turns: 1,
    horizon: 1,
    decisions: [
      {
        turn: 1,
        side: 'Allied',
        accepted: [
          { type: 'plan', unit: 1, goal: hex(2, 0) },
          { type: 'move', unit: 1, path: [hex(0, 0), hex(1, 0)] },
          { type: 'pass' },
        ],
        ended_turn: true,
      },
      { turn: 1, side: 'Axis', accepted: [{ type: 'pass' }], ended_turn: true },
    ],
    events: [],
  };
  const week = buildStory(withPlans, scene()).weeks[0];
  assert.equal(week.sides.Allied.plans, 1);
  assert.equal(week.sides.Allied.moves, 1);
  assert.equal(week.sides.Allied.passes, 1);
  assert.equal(week.sides.Axis.plans, 0);
  assert.equal(week.sides.Axis.passes, 1);
});

test('turning points rank a capture above a destroyed unit and a fight below both', () => {
  const points = buildTurningPoints(buildStory(record(), scene()));
  assert.equal(points[0].kind, 'objective');
  assert.equal(points[0].turn, 1);
  assert.equal(points[0].title, 'Allied take Ain');
  const loss = points.find((point) => point.kind === 'loss')!;
  assert.equal(loss.turn, 2);
  assert.equal(loss.title, 'Axis lose Panzer 2');
  const fight = points.find((point) => point.kind === 'attack')!;
  assert.equal(fight.title, '7th Armoured attacks Panzer 2 at 3:1');
  assert.equal(fight.detail, 'Losses 1/2, result AR.');
  assert.ok(points.indexOf(points[0]) < points.indexOf(loss));
  assert.ok(points.indexOf(loss) < points.indexOf(fight));
});

test('a contested hex that becomes held is not called previously unheld', () => {
  const before = { Allied: [], Axis: [], contested: ['Ain'], unheld: ['Barda'] };
  const after = { Allied: ['Ain'], Axis: [], contested: [], unheld: ['Barda'] };
  const changes = objectiveChanges(before, after);
  assert.equal(changes.length, 1);
  assert.equal(changes[0].wasContested, true);

  const contestedScene = scene();
  contestedScene.objectives = [hex(1, 0)];
  contestedScene.units = [
    { id: 1, name: 'Allied', side: 'Allied', strength: 5, kind: 'Armour', hex: hex(1, 0) },
    { id: 2, name: 'Axis', side: 'Axis', strength: 5, kind: 'Armour', hex: hex(1, 0) },
  ] as never;
  const recordWithContested: RecordFile = {
    turns: 2,
    horizon: 2,
    decisions: [],
    events: [
      { type: 'elimination', turn: 1, unit: 2, name: 'Axis', side: 'Axis' },
    ],
  };
  const story = buildStory(recordWithContested, contestedScene);
  const narrator = createCommentator(story);
  assert.ok(
    narrator.forWeek(1)!.lines.includes('Allied take Ain from a contested hex.'),
    narrator.forWeek(1)!.lines.join('\n'),
  );
  const point = buildTurningPoints(story).find(
    (entry) => entry.kind === 'objective' && entry.turn === 1,
  );
  assert.equal(point?.detail, 'Previously contested.');
});

test('form strips and turning points do not leak weeks past the playhead', () => {
  const story = buildStory(record(), scene());
  assert.deepEqual(weeksUpTo(story.weeks, 2).map((week) => week.turn), [1, 2]);
  assert.deepEqual(weeksUpTo(story.weeks, 0), []);

  const point = (kind: TurningPoint['kind'], turn: number, weight: number): TurningPoint => ({
    id: `${kind}-${turn}`,
    turn,
    kind,
    weight,
    title: `${kind} ${turn}`,
    detail: '',
  });
  const points = [
    point('loss', 5, 100),
    point('loss', 1, 90),
    point('objective', 3, 80),
    point('attack', 2, 70),
    point('convoy', 3, 60),
  ];
  const visible = turningPointsUpTo(points, 3, 8, 1);
  assert.deepEqual(visible.map((entry) => entry.id), ['loss-1', 'objective-3', 'attack-2', 'convoy-3']);
  assert.equal(visible.some((entry) => entry.turn > 3), false);
});

test('a refusal repeated week after week becomes a turning point', () => {
  const refusal = 'OutOfFuel: needs 40 CP, has 10';
  const repeated: RecordFile = {
    turns: 2,
    horizon: 2,
    decisions: [
      {
        turn: 1,
        side: 'Axis',
        rejected: [1, 2, 3].map((unit) => ({
          action: { type: 'move', unit },
          error: refusal,
          code: 'OutOfFuel',
        })),
        ended_turn: true,
      },
      {
        turn: 2,
        side: 'Axis',
        rejected: [1, 2, 3].map((unit) => ({
          action: { type: 'move', unit },
          error: refusal,
          code: 'OutOfFuel',
        })),
        ended_turn: true,
      },
    ],
    events: [],
  };
  const points = buildTurningPoints(buildStory(repeated, scene())).filter(
    (point) => point.kind === 'refusal',
  );
  assert.equal(points.length, 1);
  assert.equal(points[0].turn, 2);
  assert.equal(points[0].title, 'Axis: 6 orders refused over 2 weeks');
  assert.equal(points[0].detail, 'All 6 because the unit was out of fuel.');
});

test('ordinals read aloud, including past the teens', () => {
  assert.equal(ordinal(1), 'first');
  assert.equal(ordinal(9), 'ninth');
  assert.equal(ordinal(11), 'eleventh');
  assert.equal(ordinal(20), 'twentieth');
  assert.equal(ordinal(21), 'twenty-first');
  assert.equal(ordinal(30), 'thirtieth');
  assert.equal(ordinal(42), 'forty-second');
  assert.equal(ordinal(113), '113th');
});
