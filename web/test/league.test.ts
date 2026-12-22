import assert from 'node:assert/strict';
import test from 'node:test';
import { withThought } from '../src/data.ts';
import { memoryPhrase, rankPlayers } from '../src/league.ts';
import { costText, money, shortCount, timeText, tokenText } from '../src/usage.ts';

const seat = (name: string, memory: string | null = null) => ({ name, model: null, memory });
const row = (axis: string, allied: string, winner: 'Axis' | 'Allied' | null) => ({
  file: 'game_1.json', finished_ms: 0, axis: seat(axis, 'graph'), allied: seat(allied), winner,
  reason: 'ObjectiveControl', allied_score: 0, axis_score: 0, turns: 111, horizon: 111,
  illegal_allied: 2, illegal_axis: 4, orders_allied: 0, orders_axis: 0,
});

test('ratings follow the bench rule: 1500 to start, K of 32', () => {
  const [first, second] = rankPlayers([row('a', 'b', 'Axis')]);
  assert.deepEqual([first.name, first.rating, first.won, first.illegal], ['a', 1516, 1, 4]);
  assert.deepEqual([second.name, second.rating, second.lost, second.illegal], ['b', 1484, 1, 2]);
  assert.deepEqual(first.history, [1500, 1516]);
});

test('a draw between equals moves nothing, and self-play is left out', () => {
  assert.deepEqual(rankPlayers([row('a', 'b', null)]).map((p) => [p.rating, p.drawn]), [[1500, 1], [1500, 1]]);
  assert.deepEqual(rankPlayers([row('a', 'a', 'Axis')]), []);
});

test('memory reads as a phrase', () => {
  assert.equal(memoryPhrase('graph'), 'graph memory');
  assert.equal(memoryPhrase('off'), 'no memory');
});

const used = (more = {}) => ({
  agentTurns: 4, inputTokens: 40000, cachedTokens: 0, outputTokens: 1200, reasoningTokens: 800,
  modelMs: 192000, costUsd: 0.034, estimated: true, uncounted: 0, unpriced: 0, ...more,
});

test('what players used adds up over the games that counted it', () => {
  const old = row('a', 'b', 'Axis');
  const priced = { ...old, axis: { ...old.axis, usage: used() } };
  const unpriced = { ...old, axis: { ...old.axis, usage: used({ costUsd: undefined, unpriced: 4 }) } };
  const players = rankPlayers([old, priced, unpriced]);
  assert.deepEqual(players[0].used, {
    games: 2, tokens: 82400, agentTurns: 8, modelMs: 384000, costUsd: 0.034, pricedGames: 1, estimated: true, partial: false,
  });
  assert.equal(players[1].used.games, 0);
});

test('usage says what is known and what is not', () => {
  assert.equal(tokenText(used()), '41.2k');
  assert.equal(tokenText(used({ uncounted: 1 })), 'at least 41.2k');
  assert.equal(tokenText(used({ uncounted: 4 })), 'unknown');
  assert.equal(costText(used()), 'about $0.034');
  assert.equal(costText(used({ costUsd: undefined })), 'unknown');
  assert.deepEqual([0, 0.00001, 0.0034, 2.5].map(money), ['$0', 'under $0.0001', '$0.0034', '$2.50']);
  assert.deepEqual([950, 999949, 999950].map(shortCount), ['950', '999.9k', '1.0M']);
  assert.deepEqual([48000, 192000, 3840000].map(timeText), ['48 s', '3 min 12 s', '1 h 4 min']);
});

test('thoughts join the last call of their own side', () => {
  const say = (side: 'Axis' | 'Allied', kind: 'asked' | 'thinking', text: string) => ({ side, turn: 1, part: { kind, text } });
  let calls = withThought([], say('Axis', 'asked', ''));
  calls = withThought(calls, say('Allied', 'asked', ''));
  calls = withThought(calls, say('Axis', 'thinking', 'hold '));
  calls = withThought(calls, say('Axis', 'thinking', 'Tobruk'));
  assert.deepEqual(calls.map((c) => [c.side, c.parts.length]), [['Axis', 2], ['Allied', 1]]);
  assert.equal(calls[0].parts[1].text, 'hold Tobruk');
  for (let i = 0; i < 10; i += 1) calls = withThought(calls, say('Allied', 'asked', ''));
  assert.deepEqual([calls.filter((c) => c.side === 'Axis').length, calls.filter((c) => c.side === 'Allied').length], [1, 8]);
});
