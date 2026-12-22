import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { Brain } from '../src/brain.ts';
import { hashingEmbedder, openAiEmbedder } from '../src/embed.ts';
import { fakeLlm } from '../src/llm.ts';
import { Store } from '../src/store.ts';

function withBrain(run: (brain: Brain, dir: string) => Promise<void>, options: { llm?: boolean; embedder?: boolean } = {}) {
  return async () => {
    const dir = mkdtempSync(join(tmpdir(), 'memory-'));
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
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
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

test('a note on a session nobody started still links the entities it is about', withBrain(async (brain) => {
  // The MCP client's default session is "adhoc"; before this, WRITE_EPISODE's
  // MATCH on a missing Session silently dropped every entity link after it.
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
}));

test('a superseded note does not come back through the log', withBrain(async (brain) => {
  // The log is immutable, but "what do I currently believe" must stop serving the
  // event that taught the old value. Otherwise recall contradicts itself.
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
  const history = brain.transcripts.search('small margin', { openOnly: false });
  assert.equal(history.length, 1, 'a closed event remains in the log');
  const open = brain.transcripts.search('small margin', { openOnly: true });
  assert.equal(open.length, 0, 'but it is not an open belief');
}));

test('a neighbour below the embedder floor is not about the query', async () => {
  // bge-small scores any two English sentences at ~0.7, so a top-k over four
  // facts always returns three of them: a question about petrol came back with a
  // note about impassable terrain. The floor is what makes nearest mean related.
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
  const dim = 4;
  const embedder = {
    id: 'test:floor',
    dim,
    relevanceFloor: 0.76,
    async embed(texts: string[]) {
      // Axis 0 for fuel, axis 1 for anything else: similarity is 1 or 0, so the
      // test measures the floor rather than a model's mood.
      return texts.map((text) => {
        const vector = new Array(dim).fill(0);
        vector[text.toLowerCase().includes('fuel') ? 0 : 1] = 1;
        return vector;
      });
    },
  };
  const brain = Brain.open({ root: dir, player: 'axis-01', embedder });
  try {
    await brain.note({
      sessionId: 'test-session',
      text: 'Fuel evaporates at 9 percent a week',
      slot: 'fuel',
      entities: ['fuel'],
    });
    const near = await brain.recall({ query: 'how fast does fuel go off' });
    assert.ok(near.pointers.some((p) => p.via === 'vector'), 'the fact about fuel should come back');
    const far = await brain.recall({ query: 'which garrison held Tobruk' });
    assert.equal(far.block, '', 'an unrelated question returns nothing, not the nearest lie');
  } finally {
    brain.close();
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the built-in embedder floors are on the scale the store scores with', async () => {
  // The store scores (1 + cosine) / 2. A floor written as a cosine is below every
  // score, so it filters nothing and an unrelated question returns every fact.
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
  const brain = Brain.open({ root: dir, player: 'axis-01', embedder: hashingEmbedder() });
  try {
    await brain.note({ sessionId: 's', text: 'Fuel evaporates at nine percent weekly', slot: 'fuel', entities: ['fuel'] });
    const far = await brain.recall({ query: 'which garrison held Tobruk' });
    assert.ok(!far.pointers.some((p) => p.via === 'vector'), 'no shared words, so not a neighbour');
  } finally {
    brain.close();
    rmSync(dir, { recursive: true, force: true });
  }
  assert.ok(openAiEmbedder({ baseUrl: 'http://x', model: 'm', dim: 4 }).relevanceFloor > 0.5);
  assert.equal(openAiEmbedder({ baseUrl: 'http://x', model: 'm', dim: 4, relevanceFloor: 0.72 }).relevanceFloor, 0.72);
});

test('the query prefix goes on what is searched for, not on what is stored', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
  const sent: string[] = [];
  t.mock.method(globalThis, 'fetch', async (_url: string, init: { body: string }) => {
    const { input } = JSON.parse(init.body) as { input: string[] };
    sent.push(...input);
    return Response.json({ data: input.map((_, index) => ({ index, embedding: [1, 0, 0, 0] })) });
  });
  const embedder = openAiEmbedder({ baseUrl: 'http://x', model: 'm', dim: 4, queryPrefix: 'Query:' });
  const brain = Brain.open({ root: dir, player: 'axis-01', embedder });
  try {
    await brain.note({ sessionId: 's', text: 'Fuel evaporates', slot: 'fuel', entities: ['fuel'] });
    await brain.recall({ query: 'petrol losses' });
    assert.ok(sent.includes('Fuel evaporates'), 'a note is embedded as it is');
    assert.ok(sent.includes('Query:petrol losses'), 'a query carries the prefix');
    assert.equal(sent.filter((text) => text.startsWith('Query:')).length, 1);
  } finally {
    brain.close();
    rmSync(dir, { recursive: true, force: true });
  }
});

test('opening a store does not rewrite it', async () => {
  // The committed brain ships in the repository, so a `serve` or an inspector
  // visit must be a read: `git status` showing a modified store is a judge's
  // first impression, and it should be a clean tree.
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
  const path = join(dir, 'graph.rl');
  const stamp = () => {
    const store = Store.open(path);
    const meta = store.one<{ updatedAt?: string }>(
      `MATCH (m:Meta {key: 'schema'}) RETURN toString(m.updatedAt) AS updatedAt`,
    );
    store.close();
    return meta?.updatedAt;
  };
  try {
    const first = stamp();
    assert.ok(first, 'a new store stamps itself');
    assert.equal(stamp(), first, 'reopening an unchanged store leaves it untouched');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('two players in one root do not share a memory', async () => {
  // A brain is per player: players/<player>/graph.rl plus its own transcript log.
  // The harness gives each seat its own player id, so an agent remembers its own
  // past games and never the opponent's.
  const dir = mkdtempSync(join(tmpdir(), 'memory-'));
  const alice = Brain.open({ root: dir, player: 'alice' });
  const bob = Brain.open({ root: dir, player: 'bob' });
  try {
    await alice.note({
      sessionId: 'alice-1',
      text: 'Fuel evaporates at 9 percent a week, so carry a 10 percent margin',
      slot: 'fuel',
      entities: ['fuel'],
    });
    assert.ok(existsSync(join(dir, 'alice', 'graph.rl')), 'each player owns a store');
    assert.ok(existsSync(join(dir, 'bob', 'graph.rl')));

    const mine = await alice.recall({ query: 'how fast does fuel evaporate' });
    assert.ok(mine.block.includes('9 percent'), 'the writer can recall what it wrote');

    const theirs = await bob.recall({ query: 'how fast does fuel evaporate' });
    assert.equal(theirs.block, '', 'the other player starts empty');
    assert.equal(bob.stats().facts, 0);
  } finally {
    alice.close();
    bob.close();
    rmSync(dir, { recursive: true, force: true });
  }
});

/**
 * The turn a question names is not a guess. Entity-anchored traversal happily
 * returns the most recent episode that mentions a unit, which for a 111-turn game
 * is the last week of the war; a caller that said "week 50" must get week 50.
 */
test('a named turn outranks the episodes entity traversal prefers', withBrain(async (brain) => {
  const session = brain.startSession({ id: 'long-game', scenario: 'compass', seed: 7 });
  for (const turn of [1, 2, 50, 111]) {
    await brain.writeEpisodeEmbedded({
      sessionId: session,
      id: `${session}/t${turn}`,
      kind: 'turn',
      turn,
      text: `Game-Turn ${turn}: convoy ${turn * 100} t; unit 4 in supply`,
      entities: ['unit/4'],
    });
  }
  const recall = await brain.recall({ query: 'turn 50 Axis', entities: ['unit/4'], session, limit: 4 });
  const first = recall.pointers[0];
  assert.match(String(first?.text), /^Game-Turn 50:/, `expected week 50 first, got ${first?.text}`);
  assert.ok(recall.pointers.length > 1, 'the other hits still answer around it');
}));

/**
 * A fact that names the game it came from is a learning; a fact floating alone is
 * indistinguishable from a write that half failed. `FROM` is the citation, but it
 * only exists while the episode does - the session link is the durable one.
 */
test('derived nodes are linked to the session they were learned in', withBrain(async (brain, dir) => {
  brain.close();
  const learning = Brain.open({
    root: dir,
    player: 'axis-01',
    llm: fakeLlm([
      {
        reusable: true,
        why: 'a refusal named the cost',
        doctrines: [{ text: 'a refusal is information about the map, not an accident' }],
      },
    ]),
  });
  try {
    const session = learning.startSession({ id: 'camp-9', scenario: 'compass', seed: 9 });
    learning.appendEvents(session, [{ seq: 0, kind: 'refusal', text: 'move rejected: impassable hex' }]);
    await learning.reflect({ sessionId: session, outcome: 'draw' });

    const edges = learning.graph(80).edges.filter((edge) => edge.type === 'IN_SESSION');
    assert.ok(
      edges.some((edge) => edge.target === session && edge.source.startsWith('doc/')),
      `the doctrine points at its game, edges: ${JSON.stringify(edges)}`,
    );
    assert.equal(learning.linkDerivedToSessions(), 0, 'linking twice changes nothing');
  } finally {
    learning.close();
  }
}));
