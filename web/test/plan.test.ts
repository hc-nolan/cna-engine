import test from 'node:test';
import assert from 'node:assert/strict';
import { describePlan, readOrders } from '../src/plan.ts';
import { buildCampaign } from '../src/campaign.ts';
import type { Scene } from '../src/story.ts';

const REPLY = `[
  {"type":"plan","unit":6,"goal":{"q":0,"r":0},"note":"Maletti: take {Tobruk}, \\"then\\" hold"},
{"type":"move","unit":6,"to":{"q":0,"r":2}},{"type":"move","unit":6,"to":{"q":0,"r":0}},
{"type":"attack","attacker":7,"target":9,"airSupport":[6]},
{"type":"endTurn"}
]`;

test('orders are read in order, from whole, wrapped and half-written replies', () => {
  const kinds = (text: string) => readOrders(text).map((o) => o.kind);
  assert.deepEqual(kinds(REPLY), ['plan', 'move', 'move', 'attack', 'endTurn']);
  assert.deepEqual(kinds(`Here's my "plan" }:\n\`\`\`json\n{"actions":${REPLY}}\n\`\`\``), ['plan', 'move', 'move', 'attack', 'endTurn']);
  assert.deepEqual(kinds(REPLY.slice(0, REPLY.indexOf('"attack"') + 20)), ['plan', 'move', 'move']);
  assert.deepEqual(kinds('{"actions":[{"type":"pass"},{"type":"mo'), ['pass']);
  assert.deepEqual(kinds('I would rather not.'), []);
});

test('the spellings the server accepts are read too', () => {
  const [move, recon, goal] = readOrders(
    '[{"action":"March","unitId":3,"path":["1,2",[3,4]]},{"type":"recon","unit":4,"target":"5, -6"},{"type":"setPlan","unit":3,"to":"Tobruk"}]',
  );
  assert.deepEqual([move.kind, move.unit, move.target], ['move', 3, { q: 3, r: 4 }]);
  assert.deepEqual([recon.kind, recon.unit, recon.target], ['airRecon', 4, { q: 5, r: -6 }]);
  assert.deepEqual([goal.kind, goal.target], ['plan', 'Tobruk']);
});

const unit = (id: number, name: string, side: 'Axis' | 'Allied', q: number, r: number) => ({
  id, name, side, nationality: 'x', kind: 'Infantry', strength: 4, max_strength: 5, movement: 1, movement_allowance: 1,
  fuel: 1, fuel_capacity: 1, supply: 'InSupply', missions: 0, missions_allowance: 0, ammo: 1, ammo_capacity: 1,
  water: 1, water_capacity: 1, hex: { q, r }, has_attacked: false,
});
const scene: Scene = {
  map: { rows: 1, cols: 1, depots: [], objectives: [], hexes: [{ hex: { q: 0, r: 0 }, terrain: 'Clear', name: 'Tobruk', site: null }] },
  objectives: [{ q: 0, r: 0 }],
  depots: [],
  units: [unit(6, 'Maletti', 'Axis', 0, 5), unit(9, '7th Armoured', 'Allied', 0, 20)],
  horizon: 10,
};

test('a unit\'s orders are grouped, named and measured from where it stands', () => {
  const groups = describePlan(buildCampaign(scene, { horizon: 10, turns: 0, winner: null, decisions: [], events: [] }), 1, readOrders(REPLY));
  assert.deepEqual(groups.map((g) => g.name), ['Maletti', 'Unit 7', '']);
  assert.deepEqual(groups[0].lines.map((l) => [l.text, l.hexes]), [['Goal: Tobruk', null], ['Move to near Tobruk', 3], ['Move to Tobruk', 2]]);
  assert.equal(groups[0].lines[0].note, 'Maletti: take {Tobruk}, "then" hold');
  assert.ok(Math.abs(groups[0].lines[1].heading!) > 90, 'heads west');
  assert.equal(groups[1].lines[0].text, 'Attack 7th Armoured, with air support from Maletti');
  assert.equal(groups[2].lines[0].text, 'End the week');
  assert.equal(describePlan(null, 1, readOrders(REPLY))[0].lines[0].text, 'Goal: hex 0, 0');
});
