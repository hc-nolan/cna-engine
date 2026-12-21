import assert from 'node:assert/strict';
import { test } from 'node:test';
import { digestTurn, renderDigest, type DigestEvent } from '../src/digest.ts';

const events: DigestEvent[] = [
  { type: 'turnStart', turn: 7, side: 'Axis' },
  { type: 'convoy', turn: 7, tons: 16000 },
  { type: 'move', turn: 7, unit: 3, fuel_spent: 2 },
  { type: 'move', turn: 7, unit: 4, fuel_spent: 3 },
  { type: 'attack', turn: 7, attacker: 3, defender: 9 },
  { type: 'illegalAction', turn: 7, side: 'Allied', error: 'InvalidTarget: hex is occupied' },
  { type: 'illegalAction', turn: 7, side: 'Allied', error: 'InvalidTarget: hex is occupied' },
  { type: 'illegalAction', turn: 7, side: 'Axis', error: 'ImpassableHex: hex is impassable' },
  { type: 'evaporation', turn: 7, side: 'Axis', amount: 9, rate_percent: 6 },
  { type: 'evaporation', turn: 7, side: 'Allied', amount: 14, rate_percent: 9 },
  { type: 'supply', turn: 7, side: 'Axis', name: 'Pavia', status: 'outOfSupply' },
  { type: 'supply', turn: 7, side: 'Allied', name: '7th Armoured', status: 'inSupply' },
  { type: 'elimination', turn: 7, name: 'WDF 7th Medium Arty' },
  { type: 'pasta', turn: 7, unit: 6, note: 'extra water demand' },
  // Different turn: must not leak into week 7.
  { type: 'convoy', turn: 8, tons: 999 },
];

test('a digest keeps the numbers a summary would round away', () => {
  const digest = digestTurn(events, 7);
  assert.equal(digest.convoyTons, 16000);
  assert.equal(digest.fuelBurned, 5);
  assert.equal(digest.attacks, 1);
  assert.deepEqual(digest.refusals, { InvalidTarget: 2, ImpassableHex: 1 });
  assert.deepEqual(digest.evaporated, { Axis: 9, Allied: 14 });
  assert.deepEqual(digest.outOfSupply, { Axis: 1 });
  assert.deepEqual(digest.eliminated, ['WDF 7th Medium Arty']);
  assert.equal(digest.pastaDraws, 1);
});

test('the rendered line is readable and quotable', () => {
  const line = renderDigest(digestTurn(events, 7));
  assert.match(line, /^Game-Turn 7: /);
  assert.match(line, /convoy 16,000 t/);
  assert.match(line, /refusals 3 \(InvalidTarget 2, ImpassableHex 1\) orders/);
  assert.match(line, /evaporated 23 \(Allied 14, Axis 9\) fuel/);
  assert.match(line, /eliminated WDF 7th Medium Arty/);
  assert.doesNotMatch(line, /999/, 'events from another week must not leak in');
});

test('a quiet week still says something', () => {
  const line = renderDigest(digestTurn([{ type: 'turnStart', turn: 3 }], 3));
  assert.equal(line, 'Game-Turn 3: refusals none; attacks 0.');
});
