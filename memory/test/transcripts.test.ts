import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { Transcripts, toFtsQuery } from '../src/transcripts.ts';

function withTranscripts(run: (store: Transcripts, dir: string) => void): void {
  const dir = mkdtempSync(join(tmpdir(), 'engram-'));
  const store = Transcripts.open(join(dir, 't.sqlite'));
  try {
    run(store, dir);
  } finally {
    store.close();
    rmSync(dir, { recursive: true, force: true });
  }
}

test('appends are idempotent on (session, seq)', () => {
  withTranscripts((store) => {
    store.openSession({ id: 'game-1', scenario: 'compass', seed: 42 });
    const events = [
      { seq: 0, kind: 'turn', text: 'Axis begins Game-Turn 3', turn: 3 },
      { seq: 1, kind: 'decision', text: '7th Armoured moved to C4023', turn: 3 },
    ];
    assert.equal(store.append('game-1', events), 2);
    assert.equal(store.append('game-1', events), 0, 'a retried session writes nothing new');
    assert.equal(store.count(), 2);
  });
});

test('full-text search ranks, snippets and cites', () => {
  withTranscripts((store) => {
    store.openSession({ id: 'game-1' });
    store.openSession({ id: 'game-2' });
    store.append('game-1', [
      { seq: 10, kind: 'refusal', text: 'move rejected: 7th Armoured out of supply beyond C4023', turn: 5 },
      { seq: 11, kind: 'turn', text: 'Axis convoy delivered 400 tons at Benghazi', turn: 5 },
    ]);
    store.append('game-2', [
      { seq: 4, kind: 'turn', text: 'quiet week; no contact' },
    ]);

    const hits = store.search('supply C4023');
    assert.equal(hits.length, 1);
    assert.equal(hits[0].session, 'game-1');
    assert.equal(hits[0].seq, 10);
    assert.match(hits[0].snippet, /\[C4023\]/, 'the matched term is marked in the snippet');
    assert.ok(hits[0].score <= 0, 'bm25 returns a negative score');

    assert.equal(store.search('supply', { session: 'game-2' }).length, 0);
    assert.equal(store.read('game-1', 10, 10)[0].kind, 'refusal');
    assert.equal(store.context('game-1', 10, 1).length, 2);
  });
});

test('queries cannot smuggle FTS5 syntax', () => {
  // a repeated word adds nothing to the query, and FTS5 operators are only ever bare words
  assert.equal(toFtsQuery('convoy OR convoy'), '"convoy" AND "or"');
  assert.equal(toFtsQuery('"unbalanced'), '"unbalanced"');
  // single-character tokens are dropped as noise, and the operators with them
  assert.equal(toFtsQuery('NEAR(a b) -c *'), '"near"');
  assert.equal(toFtsQuery('  ...  '), '');
  // recall asks about a situation, so it may match on any term and let bm25 rank
  assert.equal(toFtsQuery('convoy supply benghazi', 'or'), '"convoy" OR "supply" OR "benghazi"');
});

test('a store survives close and reopen', () => {
  const dir = mkdtempSync(join(tmpdir(), 'engram-'));
  const path = join(dir, 't.sqlite');
  const first = Transcripts.open(path);
  first.openSession({ id: 'game-1' });
  first.append('game-1', [{ seq: 0, kind: 'turn', text: 'first game' }]);
  first.close();

  const second = Transcripts.open(path);
  try {
    assert.equal(second.count(), 1);
    assert.equal(second.sessions()[0].id, 'game-1');
  } finally {
    second.close();
    rmSync(dir, { recursive: true, force: true });
  }
});

test('anyTerm ignores the words every sentence has', () => {
  // `anyTerm` is how recall reads a task rather than a search box, so a single
  // match is enough to put a row in the briefing. That made "was" a match:
  // "my move was refused, what should I check" returned four destroyed
  // garrisons and squeezed the procedure's caveats out of the 1600-char block.
  const match = toFtsQuery('my move was refused, what should I check', 'or');
  for (const word of ['was', 'what', 'should', 'i', 'my']) {
    assert.ok(!match.includes(`"${word}"`), `${word} should not be searched`);
  }
  assert.ok(match.includes('refused') && match.includes('check'));

  // A strict query keeps them: `and` is used when the caller means it.
  assert.ok(toFtsQuery('unit was lost', 'and').includes('"was"'));

  // A query of nothing but stopwords searches for nothing at all.
  assert.equal(toFtsQuery('what was it', 'or'), '');
});
