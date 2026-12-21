import assert from 'node:assert/strict';
import { mkdtempSync } from 'node:fs';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

/**
 * The CLI becomes a client when a daemon owns the store (a Relate store takes one
 * writer), so the client's shape has to match the in-process brain's. This is the
 * round trip: write through the client, read it back through the client.
 */

const root = mkdtempSync(join(tmpdir(), 'engram-client-'));
process.env.ENGRAM_ROOT = root;
delete process.env.ENGRAM_URL;

test('a client can write, recall and read through the daemon', async () => {
  const { createEngramServer } = await import('../src/server.ts');
  const { EngramHttp } = await import('../src/client.ts');

  const server = createEngramServer();
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const port = (server.address() as AddressInfo).port;
  const client = new EngramHttp(`http://127.0.0.1:${port}`, 'client-test');

  try {
    const first = await client.note({
      sessionId: 's1',
      text: 'Fuel evaporates at 6 percent a week.',
      slot: 'fuel-evaporation-rate',
      entities: ['unit/5th-light'],
    });
    assert.match(first.id, /^fact\/s1\//);

    const corrected = await client.note({
      sessionId: 's1',
      text: 'Commonwealth fuel evaporates at 9 percent a week.',
      slot: 'fuel-evaporation-rate',
      entities: ['unit/5th-light'],
    });
    assert.equal(corrected.superseded, first.id, 'the correction closes the first claim');

    const recall = await client.recall({ query: 'how fast does fuel evaporate', limit: 4 });
    assert.match(recall.block, /9 percent/);
    assert.doesNotMatch(recall.block, /6 percent/);
    assert.ok(recall.approxTokens > 0);

    const hits = await client.search('evaporates', { limit: 5 });
    assert.ok(hits.length >= 1, 'the log still holds both notes');

    const window = await client.read('s1', 0, 10);
    assert.equal(window.length, 2, 'both notes are in the transcript');

    const sessions = await client.sessions();
    assert.equal(sessions[0]?.id, 's1');

    const graph = await client.graph(50);
    assert.ok(graph.nodes.some((node) => node.label === 'Fact'));
    assert.ok(graph.edges.some((edge) => edge.type === 'SUPERSEDES'));

    const stats = (await client.stats()) as { facts: number };
    assert.equal(stats.facts, 2);
  } finally {
    await new Promise<void>((resolve) => server.close(() => resolve()));
  }
});

/**
 * An episode written through the daemon must keep its turn. The route dropped it
 * for every live game, so "what happened in week 19" fell back to cosine and the
 * nearest week won - a bug the import path could never show, because the CLI
 * passes the field itself.
 */
test('an episode keeps the turn it was written for', async () => {
  const { createEngramServer } = await import('../src/server.ts');

  const server = createEngramServer();
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const port = (server.address() as AddressInfo).port;

  try {
    const response = await fetch(`http://127.0.0.1:${port}/v1/turn-test/episode`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        session: 'live-session',
        id: 'live-session/t19',
        kind: 'turn',
        turn: 19,
        text: 'Game-Turn 19: a convoy delivered 12000 tons',
        entities: [],
      }),
    });
    assert.equal(response.status, 200);

    const recall = await fetch(`http://127.0.0.1:${port}/v1/turn-test/recall`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ query: 'what happened in week 19', session: 'live-session', limit: 3 }),
    });
    const body = (await recall.json()) as { block?: string };
    assert.match(body.block ?? '', /12000/, 'the turn is found by its number, not by nearest meaning');
  } finally {
    await new Promise<void>((resolve) => server.close(() => resolve()));
  }
});
