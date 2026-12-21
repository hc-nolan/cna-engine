import assert from 'node:assert/strict';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { League, resultFor } from '../src/league.ts';

function league(): League {
  return League.open(join(mkdtempSync(join(tmpdir(), 'league-')), 'league.rl'));
}

const game = (id: string, winner: 'Allied' | 'Axis' | null, allied: string, axis: string) => ({
  id,
  scenario: 'compass',
  seed: 5,
  turns: 12,
  winner,
  playedAt: new Date().toISOString(),
  players: [
    {
      player: allied,
      side: 'Allied' as const,
      result: resultFor('Allied', winner),
      orders: 60,
      refused: 4,
      model: 'glm-allied',
      mode: 'graph',
      recalls: 12,
      blocks: 9,
      learned: 5,
    },
    {
      player: axis,
      side: 'Axis' as const,
      result: resultFor('Axis', winner),
      orders: 50,
      refused: 2,
      model: 'glm-axis',
      mode: 'graph',
    },
  ],
});

test('a game is a node and each player an edge into it', () => {
  const l = league();
  l.record(game('g1', 'Axis', 'p-a', 'p-b'));
  const rows = l.leaderboard();
  assert.equal(rows.length, 2);
  const a = rows.find((r) => r.player === 'p-a')!;
  const b = rows.find((r) => r.player === 'p-b')!;
  assert.equal(a.wins, 0);
  assert.equal(a.games, 1);
  assert.equal(b.wins, 1);
  // Memory activity travels with the edge, so the table can show whether an arm
  // was ever actually consulted.
  assert.equal(a.recalls, 12);
  assert.equal(a.blocks, 9);
  assert.equal(a.learned, 5);
  l.close();
});

test('recording the same game twice does not double the table', () => {
  const l = league();
  l.record(game('g1', 'Allied', 'p-a', 'p-b'));
  l.record(game('g1', 'Allied', 'p-a', 'p-b'));
  const a = l.leaderboard().find((r) => r.player === 'p-a')!;
  assert.equal(a.games, 1);
  assert.equal(a.wins, 1);
  l.close();
});

test('with no winner both players draw', () => {
  assert.equal(resultFor('Allied', null), 'draw');
  assert.equal(resultFor('Axis', 'Axis'), 'win');
  assert.equal(resultFor('Allied', 'Axis'), 'loss');
});
