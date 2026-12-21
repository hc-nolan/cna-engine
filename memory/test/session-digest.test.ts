//! What the reflector is shown decides what it can learn. These tests hold the
//! shape of a session digest still: the numbers, the moment budget, and the fact
//! that one repeated mistake cannot fill the whole of it.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sessionDigest } from '../src/brain.ts';
import type { EventRow } from '../src/transcripts.ts';

function row(seq: number, kind: string, text: string, turn = 1, side = 'Axis'): EventRow {
  return { seq, kind, text, turn, side };
}

/** A campaign as the transcript actually looks: a hundred identical refusals,
 *  hundreds of moves and plans, a handful of attacks, and a result. */
function campaign(): EventRow[] {
  const rows: EventRow[] = [row(1, 'convoy', 'delivered 16000 tons')];
  let seq = 2;
  for (let turn = 1; turn <= 100; turn += 1) {
    rows.push(row(seq++, 'turnStart', `week ${turn}`, turn));
    // Two unit turns a week, each ordering a plan and a move.
    for (const unit of [7, 12]) {
      rows.push(row(seq++, 'plan', `unit ${unit} goal 34,89 note 7th Armoured: Sidi Barrani, then hold`, turn));
      rows.push(row(seq++, 'move', `unit ${unit} moved 6 hexes`, turn));
    }
    if (turn % 33 === 0) {
      rows.push(row(seq++, 'attack', `unit 7 attacked unit 12`, turn));
    }
    // The mistake, repeated every week or two, with the long engine explanation.
    if (turn % 2 === 0) {
      rows.push(
        row(
          seq++,
          'refusal',
          'order refused for unit 12: Blocked: unit has no legal move this week: boxed in by units or terrain',
          turn,
        ),
      );
    }
  }
  rows.push(row(seq++, 'victory', 'the game ends: Axis victory', 100));
  return rows;
}

test('the shape counts what the moments collapse', () => {
  const digest = sessionDigest(campaign(), 8000);
  assert.match(digest, /refusals: 50x Blocked/, 'the histogram is the count that matters');
  assert.match(digest, /kinds: .*refusal 50/);
});

test('one repeated mistake does not fill the budget', () => {
  const digest = sessionDigest(campaign(), 8000);
  const repeated = digest.split('\n').filter((line) => /no legal move/.test(line));
  assert.equal(repeated.length, 1, `the same refusal appeared ${repeated.length} times`);
  assert.match(repeated[0], /×50/, 'and it says how often it happened');
});

test('the end of the game survives the start of it', () => {
  const digest = sessionDigest(campaign(), 8000);
  assert.match(digest, /attack/, 'the attacks are what the reflector has to explain');
  assert.match(digest, /victory/, 'and the outcome must never be budgeted out');
});

test('a short session is shown whole', () => {
  const rows = [
    row(1, 'turnStart', 'week 1', 1),
    row(2, 'move', 'unit 3 moved 2 hexes', 1),
    row(3, 'victory', 'Allied victory', 1),
  ];
  const digest = sessionDigest(rows, 8000);
  const moments = digest.split('moments:\n')[1].trim().split('\n');
  assert.equal(moments.length, 3, 'every row of a small session is worth showing');
  // Lessons first, then the body of play: the outcome is what the reflector is
  // asked to explain, so it is never the line that gets budgeted out.
  assert.match(moments[0], /victory/);
});

test('a huge session still answers within its budget', () => {
  const rows = campaign();
  const digest = sessionDigest(rows, 2000);
  assert.ok(digest.length <= 2000 + 400, `digest was ${digest.length} characters`);
});
