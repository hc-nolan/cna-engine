import assert from 'node:assert/strict';
import test from 'node:test';
import { copyOf, idFromName, newPlayerDraft, playerPayload, playerProblem } from '../src/players.ts';
import type { PlayerInfo } from '../src/types';

const saved = {
  id: 'glm', name: 'GLM - High', provider: 'OpenAiCompatible', provider_id: 'zen', model: 'glm-5',
  thinking: { reasoning_effort: 'high', temperature: 0.699999988079071 },
  memory: { player: 'glm', mode: 'graph' },
} as PlayerInfo;
const draft = (name: string, id = '') => newPlayerDraft(1, { name, id, model: 'm' });

test('an ID follows the name', () => {
  assert.equal(idFromName('DSV4.1F - Smart'), 'dsv4.1f-smart');
  assert.equal(idFromName('../ up..there! '), 'up.there');
  assert.equal(playerPayload(draft('GLM Low'), 'zen').id, 'glm-low');
});

test('a new player cannot take over anyone else\'s results or memory', () => {
  const why = (name: string, id = '') => playerProblem([draft(name, id)], [saved], ['Old Hand'], false)?.[1] ?? '';
  assert.match(why('GLM - High', 'other'), /already a player/);
  assert.match(why('New', 'glm'), /already in use/);
  assert.match(why('Old Hand'), /already played/);
  assert.match(why('old hand'), /past games/);
  assert.equal(why('New'), '');
});

test('a copy keeps the settings but not the name, ID or memory', () => {
  const copy = { ...copyOf(saved, 2), name: 'GLM - Low' };
  assert.deepEqual(playerPayload(copy, 'zen'), {
    id: 'glm-low', provider_id: 'zen', model: 'glm-5', temperature: 0.7, name: 'GLM - Low',
    reasoning_effort: 'high', memory: 'glm-low', memory_mode: 'graph',
  });
});
