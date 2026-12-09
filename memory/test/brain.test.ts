import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { Brain } from '../src/brain.ts';
import { hashingEmbedder } from '../src/embed.ts';
import { fakeLlm } from '../src/llm.ts';
import { Store } from '../src/store.ts';

function withBrain(run: (brain: Brain, dir: string) => Promise<void>, options: { llm?: boolean; embedder?: boolean } = {}) {
  return async () => {
    const dir = mkdtempSync(join(tmpdir(), 'engram-'));
    const brain = Brain.open({
      root: dir,
      player: 'axis-01',
      embedder: options.embedder ? hashingEmbedder(64) : undefined,
      llm: options.llm ? fakeLlm([]) : undefined,
    });
    try {
      await run(brain, dir);
    } finally {
      brain.close();
      rmSync(dir, { recursive: true, force: true });
    }
  };
}

test('schema install is idempotent', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'engram-'));
  try {
    const path = join(dir, 'graph.rl');
    Store.open(path).close();
    const reopened = Store.open(path);
    const stats = reopened.stats();
    assert.equal(stats.facts, 0);
    reopened.close();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('a note is recalled by the entity it is about, with a citation', withBrain(async (brain) => {
  const session = brain.startSession({ id: 'game-42', scenario: 'compass', seed: 42 });
  brain.appendEvents(session, [
    { seq: 0, kind: 'turn', text: 'Axis begins Game-Turn 3', turn: 3 },
    { seq: 1, kind: 'refusal', text: 'move rejected: out of supply beyond C4023', turn: 3 },
  ]);
  const note = await brain.note({
    sessionId: session,
    text: '7th Armoured cannot outrun its supply line past C4023: it loses a strength point per turn out of supply.',
    entities: ['unit/cw/7th-armoured', 'hex/C4023'],
    slot: 'unit/cw/7th-armoured/supply-range',
  });
  assert.match(note.id, /^fact\//);

  const recall = await brain.recall({ entities: ['unit/cw/7th-armoured'] });
  assert.ok(recall.pointers.length >= 1, 'the note is recalled');
  const fact = recall.pointers.find((p) => p.text.includes('supply line'));
  assert.ok(fact, 'the fact is among the pointers');
  assert.match(fact.citation, /^game-42#\d+$/);
  assert.match(recall.block, /^\[MEMORY\]/);
  assert.ok(recall.approxTokens < 600, 'a recall block stays small');
}));

test('a corrected note closes its predecessor instead of overwriting it', withBrain(async (brain) => {
  const session = brain.startSession({ id: 'game-42' });
  await brain.note({ sessionId: session, text: 'supply range is 4 hexes', entities: ['unit/x'], slot: 'unit/x/range' });
  const second = await brain.note({ sessionId: session, text: 'supply range is 3 hexes in rough', entities: ['unit/x'], slot: 'unit/x/range' });
  assert.ok(second.superseded, 'the first fact was superseded');

  const open = await brain.recall({ entities: ['unit/x'] });
  assert.equal(open.pointers.filter((p) => p.kind === 'fact').length, 1, 'only the current fact is recalled');
  assert.match(open.pointers[0].text, /3 hexes/);

  // The superseded fact is still in the graph: nothing is deleted.
  const chain = brain.store.all<{ old: string }>(
    'MATCH (new:Fact)-[:SUPERSEDES]->(old:Fact) RETURN old.text AS old',
  );
  assert.equal(chain.length, 1);
  assert.match(chain[0].old, /4 hexes/);
}));

test('transcript search finds a past session without any graph node', withBrain(async (brain) => {
  const first = brain.startSession({ id: 'game-1' });
  brain.appendEvents(first, [
    { seq: 0, kind: 'turn', text: 'the Axis convoy reached Benghazi with 400 tons of fuel' },
  ]);
  const second = brain.startSession({ id: 'game-2' });
  brain.appendEvents(second, [{ seq: 0, kind: 'turn', text: 'nothing happened' }]);

  const recall = await brain.recall({ query: 'convoy Benghazi fuel', limit: 4 });
  const hit = recall.pointers.find((p) => p.kind === 'transcript');
  assert.ok(hit, 'the earlier session is found by text alone');
  assert.match(hit.citation, /^game-1#0$/);
}));

test('reflect is gated: a session that taught nothing writes nothing', withBrain(async (brain, dir) => {
  brain.close();
  const gated = Brain.open({
    root: dir,
    player: 'axis-01',
    llm: fakeLlm([{ reusable: false, why: 'routine moves, nothing generalizable' }]),
  });
  try {
    const session = gated.startSession({ id: 'game-1' });
    gated.appendEvents(session, [{ seq: 0, kind: 'turn', text: 'moved some units' }]);
    const reflection = await gated.reflect({ sessionId: session });
    assert.equal(reflection.reusable, false);
    assert.deepEqual(reflection.written, { procedures: 0, doctrines: 0, facts: 0 });
    assert.equal(gated.store.stats().procedures, 0);
  } finally {
    gated.close();
  }
}, {}));

test('reflect writes a procedure that a later session can recall', withBrain(async (brain, dir) => {
  brain.close();
  const learning = Brain.open({
    root: dir,
    player: 'axis-01',
    llm: fakeLlm([
      {
        reusable: true,
        why: 'it worked out how to measure whether a formation is outrunning supply',
        procedures: [
          {
            title: 'Measure whether a formation outruns supply',
            steps: [
              'take the hex distance from the formation to its nearest stocked depot',
              'trace the road network; a rough-ground hexside costs one hex of reach',
              'compare with the fuel draw per Game-Turn',
            ],
            caveats: ['truck delivery extends reach by 12 hexes but consumes a truck point'],
            about: ['unit/cw/7th-armoured', 'concept/supply-range'],
          },
        ],
        doctrines: [{ text: 'hold armour within reach of a stocked depot', about: ['concept/supply-range'] }],
      },
    ]),
  });
  try {
    const session = learning.startSession({ id: 'game-1' });
    learning.appendEvents(session, [{ seq: 0, kind: 'refusal', text: 'move rejected: out of supply' }]);
    const reflection = await learning.reflect({ sessionId: session, outcome: 'draw' });
    assert.equal(reflection.reusable, true);
    assert.equal(reflection.written.procedures, 1);
    assert.equal(reflection.written.doctrines, 1);

    const recall = await learning.recall({ query: 'how do I measure supply reach', entities: ['concept/supply-range'] });
    const procedure = recall.pointers.find((p) => p.kind === 'procedure');
    assert.ok(procedure, 'the procedure surfaces');
    assert.match(procedure.text, /outruns supply/);
    assert.ok(procedure.steps && procedure.steps.length === 3, 'steps are carried, not just a title');
    assert.match(recall.block, /caveats:/, 'the block shows caveats, which is the point of storing a method');
  } finally {
    learning.close();
  }
}));

test('the graph is readable for an inspector', withBrain(async (brain) => {
  const session = brain.startSession({ id: 'game-1' });
  await brain.note({ sessionId: session, text: 'the pasta rule costs water', entities: ['concept/pasta'] });
  const graph = brain.graph();
  assert.ok(graph.nodes.length >= 3, 'player, session, episode, entity, fact');
  assert.ok(graph.edges.some((e) => e.type === 'MENTIONS'));
  assert.ok(graph.edges.some((e) => e.type === 'FROM'));
}));

test('a note on a session nobody started still links the entities it is about', async () => {
  // The MCP client's default session is "adhoc"; before this, WRITE_EPISODE's
  // MATCH on a missing Session silently dropped every entity link after it.
  await withBrain('adhoc-entities', async (brain) => {
    await brain.note({
      sessionId: 'never-started',
      text: 'The 5th Light cannot move without fuel, and fuel evaporates.',
      entities: ['unit/5th-light'],
    });

    const graph = brain.graph(50);
    const entity = graph.nodes.find((node) => node.id === 'unit/5th-light');
    assert.ok(entity, 'entity node should exist');
    assert.ok(
      graph.edges.some((edge) => edge.source === 'never-started/note/0' && edge.target === 'unit/5th-light'),
      'episode should mention the entity',
    );

    const recall = await brain.recall({ entities: ['unit/5th-light'] });
    assert.match(recall.block, /5th Light|cannot move/);
  });
});

test('a superseded note does not come back through the log', async () => {
  // The log is immutable, but "what do I currently believe" must stop serving the
  // event that taught the old value. Otherwise recall contradicts itself.
  await withBrain('supersede-log', async (brain) => {
    await brain.note({
      sessionId: 'gt1',
      text: 'Fuel evaporates at 6 percent a week; carry a small margin.',
      slot: 'fuel-evaporation-rate',
      entities: ['unit/5th-light'],
    });
    const corrected = await brain.note({
      sessionId: 'gt3',
      text: 'Commonwealth fuel evaporates at 9 percent a week; plan a 10 percent margin.',
      slot: 'fuel-evaporation-rate',
      entities: ['unit/5th-light'],
    });
    assert.ok(corrected.superseded, 'the second note should close the first');

    const recall = await brain.recall({ query: 'how fast does fuel evaporate' });
    assert.match(recall.block, /9 percent/, 'the open belief is served');
    assert.doesNotMatch(recall.block, /6 percent/, 'the closed belief is not');

    // The history is still readable on purpose: an explicit search finds it.
    const history = brain.transcripts.search('6 percent a week', { openOnly: false });
    assert.equal(history.length, 1, 'a closed event remains in the log');
    const open = brain.transcripts.search('6 percent a week', { openOnly: true });
    assert.equal(open.length, 0, 'but it is not an open belief');
  });
});
