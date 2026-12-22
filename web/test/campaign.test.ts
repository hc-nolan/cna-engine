import test from 'node:test';
import assert from 'node:assert/strict';
import { buildCampaign, heldArea, resultText, sideTotals, weekOrders, weekStory } from '../src/campaign.ts';
import type { Scene, RecordFile } from '../src/story.ts';

const unit = (id: number, name: string, side: 'Axis' | 'Allied', q: number, r: number) => ({
  id, name, side, nationality: 'x', kind: 'Infantry', strength: 4, max_strength: 5, movement: 1, movement_allowance: 1,
  fuel: 1, fuel_capacity: 1, supply: 'InSupply', missions: 0, missions_allowance: 0, ammo: 1, ammo_capacity: 1,
  water: 1, water_capacity: 1, hex: { q, r }, has_attacked: false,
});

const scene: Scene = {
  map: { rows: 1, cols: 1, depots: [], objectives: [], hexes: [
    { hex: { q: 0, r: 0 }, terrain: 'Clear', name: 'Tobruk', site: null },
    { hex: { q: 0, r: 20 }, terrain: 'Clear', name: 'Cairo', site: null },
  ] },
  objectives: [{ q: 0, r: 0 }, { q: 0, r: 20 }],
  depots: [],
  units: [unit(1, 'Ariete', 'Axis', 0, 3), unit(2, '7th Armoured', 'Allied', 0, 20)],
  horizon: 10,
};
const record: RecordFile = {
  horizon: 10,
  turns: 3,
  winner: 'Axis',
  decisions: [
    { turn: 1, side: 'Axis', accepted: [{ type: 'move', unit: 1, path: [{ q: 0, r: 1 }, { q: 0, r: 0 }] }],
      rejected: [{ action: { type: 'attack', attacker: 1, target: 2 }, error: 'NotAdjacent: too far' }] },
  ],
  events: [
    { type: 'move', turn: 1, unit: 1, from: { q: 0, r: 3 }, to: { q: 0, r: 0 } },
    { type: 'pasta', turn: 1, unit: 1, name: 'Ariete' },
    { type: 'supply', turn: 2, unit: 1, side: 'Axis', status: 'outOfSupply' },
    { type: 'attack', turn: 3, attacker: 1, defender: 2, attacker_losses: 1, defender_losses: 4 },
    { type: 'elimination', turn: 3, unit: 2, name: '7th Armoured', side: 'Allied' },
  ],
};

test('one frame per week, with the opening position first', () => {
  const c = buildCampaign(scene, record);
  assert.deepEqual(c.frames.map((f) => f.week), [0, 1, 2, 3]);
  assert.deepEqual(c.frames.map((f) => f.owners), [[null, 'Allied'], ['Axis', 'Allied'], ['Axis', 'Allied'], ['Axis', null]]);
  assert.equal(c.frames[3].units[0].cutSince, 2);
  assert.equal(c.frames[3].units[0].strength, 3);
  assert.deepEqual(c.losses, [{ week: 3, side: 'Allied', name: '7th Armoured' }]);
});

test('later frames do not change earlier ones', () => {
  const c = buildCampaign(scene, record);
  assert.deepEqual(c.frames[0].units[0].hex, { q: 0, r: 3 });
  assert.equal(c.frames[1].units[0].cutSince, null);
});

test('orders name units and places and say why one was refused', () => {
  const rows = weekOrders(buildCampaign(scene, record), 1);
  assert.equal(rows[0].text, 'Ariete moves to Tobruk');
  assert.equal(rows[1].refused, 'the target was not adjacent');
});

test('totals, chart and result wording', () => {
  const c = buildCampaign(scene, record);
  const axis = sideTotals(c, 'Axis');
  assert.equal(axis.attacks, 1);
  assert.equal(axis.weeksCut, 2);
  assert.equal(axis.illegal, 1);
  assert.equal(axis.pasta, 1);
  assert.equal(heldArea(c, 'Allied', 2), 'M0 2V1H1V1H2V2Z');
  assert.equal(heldArea(c, 'Axis', 1), 'M0 0V1H1V0Z');
  assert.equal(resultText('Axis', 'Elimination', 0, 0), 'wins by elimination');
  assert.equal(resultText('Axis', 'ObjectiveControl', 2, 0), 'wins 2 to 0');
  assert.equal(resultText('Axis', 'Points', 320, 110), 'wins 320 to 110');
  assert.equal(resultText('Allied', 'Automatic', 40, 90), 'wins outright');
  assert.equal(resultText('Axis', 'Conditions', 3, 0), 'wins on the victory conditions');
  assert.ok(weekStory(c, 3).title);
});
