#!/usr/bin/env node
/**
 * Memory's command line: the same brain the HTTP API serves, for a human at a
 * shell or an agent with a `bash` tool.
 *
 *   memory init <player>
 *   memory import-record <player> <games/live_1.json>     # a CNA game into L2 + L1
 *   memory recall <player> "how far can armour run from a depot" [--entities k1,k2]
 *   memory note <player> "<text>" --session <id> [--slot s] [--entities k1,k2]
 *   memory reflect <player> --session <id> [--outcome draw]
 *   memory search <player> "convoy benghazi"
 *   memory graph <player> | stats <player> | sessions <player>
 *   memory serve
 */

import { callerMemoryUrl, required } from './env.ts';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Brain } from './brain.ts';
import { MemoryHttp, MemoryLocal, type Memory } from './client.ts';
import { embedderFromEnv, llmFromEnv } from './server.ts';
import { digestTurn, renderDigest } from './digest.ts';
import type { EventRow } from './transcripts.ts';

const ROOT = process.env.MEMORY_ROOT ?? resolve(import.meta.dirname, '../../players');

function usage(message?: string): never {
  if (message) console.error(`error: ${message}`);
  console.error(
    [
      'memory <command> [options]',
      '',
      '  init <player>                        create a brain and print its stats',
      '  import-record <player> <record.json> load a CNA game record into the brain',
      '  recall <player> <query>              recall pointers for a situation',
      '  note <player> <text> --session <id>  keep something',
      '  reflect <player> --session <id>      ask whether anything reusable happened',
      '  search <player> <query>              full-text search the transcripts',
      '  read <player> <session> <from> <to>   read a verbatim window',
      '  sessions <player> | graph <player> | stats <player>',
      '  serve                                run the HTTP API + inspector',
      '',
      'Environment: MEMORY_ROOT, MEMORY_EMBED=none|hash|openai, MEMORY_EMBED_URL,',
      '             MEMORY_EMBED_MODEL, MEMORY_EMBED_DIM, MEMORY_LLM_URL, MEMORY_LLM_MODEL',
    ].join('\n'),
  );
  process.exit(2);
}

const openBrains: Brain[] = [];

/**
 * A brain is either in this process or behind a daemon. A Relate store takes one
 * writer, so when `memory serve` is running everything else must be a client of
 * it; MEMORY_URL in the caller's environment says which. Without it the CLI owns the store itself.
 */
async function open(player: string): Promise<Memory> {
  const url = callerMemoryUrl;
  if (url) return new MemoryHttp(url, player);
  const brain = Brain.open({ root: ROOT, player, embedder: await embedderFromEnv(), llm: llmFromEnv() });
  openBrains.push(brain);
  return new MemoryLocal(brain);
}

function parseFlags(args: string[]): { positional: string[]; flags: Map<string, string> } {
  const positional: string[] = [];
  const map = new Map<string, string>();
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg.startsWith('--')) {
      const key = arg.slice(2);
      const next = args[index + 1];
      if (next && !next.startsWith('--')) {
        map.set(key, next);
        index += 1;
      } else {
        map.set(key, 'true');
      }
    } else {
      positional.push(arg);
    }
  }
  return { positional, flags: map };
}

function list(value: string | undefined): string[] {
  return value ? value.split(',').map((item) => item.trim()).filter(Boolean) : [];
}

async function main(): Promise<void> {
  const [command, ...rest] = process.argv.slice(2);
  const { positional, flags } = parseFlags(rest);

  switch (command) {
    case 'serve': {
      const { createMemoryServer } = await import('./server.ts');
      const port = Number(required('MEMORY_PORT'));
      const host = process.env.MEMORY_HOST ?? '127.0.0.1';
      createMemoryServer().listen(port, host, () => console.log(`memory listening on http://${host}:${port}`));
      return;
    }
    case 'init': {
      const player = positional[0] ?? usage('init needs a player name');
      const brain = await open(player);
      console.log(JSON.stringify(await brain.stats(), null, 2));
      brain.close();
      return;
    }
    case 'import-record': {
      const player = positional[0];
      const file = positional[1];
      if (!player || !file) usage('import-record needs <player> <record.json>');
      const brain = Brain.open({ root: ROOT, player, embedder: await embedderFromEnv(), llm: llmFromEnv() });
      openBrains.push(brain);
      const result = await importRecord(brain, readFileSync(file, 'utf8'));
      console.log(JSON.stringify(result, null, 2));
      brain.close();
      return;
    }
    case 'recall': {
      const player = positional[0];
      const query = positional.slice(1).join(' ');
      if (!player) usage('recall needs <player> <query>');
      const brain = await open(player);
      const recall = await brain.recall({
        query,
        entities: list(flags.get('entities')),
        session: flags.get('session'),
        limit: Number(flags.get('limit') ?? 6),
      });
      console.log(recall.block || '(nothing recalled)');
      if (flags.get('json') === 'true') console.log(JSON.stringify(recall.pointers, null, 2));
      brain.close();
      return;
    }
    case 'note': {
      const player = positional[0];
      const text = positional.slice(1).join(' ');
      const session = flags.get('session');
      if (!player || !text || !session) usage('note needs <player> <text> --session <id>');
      const brain = await open(player);
      const note = await brain.note({
        sessionId: session,
        text,
        entities: list(flags.get('entities')),
        slot: flags.get('slot'),
      });
      console.log(JSON.stringify(note, null, 2));
      brain.close();
      return;
    }
    case 'reflect': {
      const player = positional[0];
      const session = flags.get('session');
      if (!player || !session) usage('reflect needs <player> --session <id>');
      const brain = await open(player);
      const reflection = await brain.reflect({ sessionId: session, outcome: flags.get('outcome') });
      console.log(JSON.stringify(reflection, null, 2));
      brain.close();
      return;
    }
    case 'search': {
      const player = positional[0];
      const query = positional.slice(1).join(' ');
      if (!player || !query) usage('search needs <player> <query>');
      const brain = await open(player);
      const hits = await brain.search(query, { limit: Number(flags.get('limit') ?? 8) });
      for (const hit of hits) console.log(`${hit.session}#${hit.seq} [${hit.kind}] ${hit.snippet}`);
      if (hits.length === 0) console.log('(no matches)');
      brain.close();
      return;
    }
    case 'read': {
      const [player, session, from, to] = positional;
      if (!player || !session) usage('read needs <player> <session> <from> <to>');
      const brain = await open(player);
      for (const event of await brain.read(session, Number(from ?? 0), Number(to ?? 20))) {
        console.log(`#${event.seq} [${event.kind}${event.turn ? ` t${event.turn}` : ''}${event.side ? ` ${event.side}` : ''}] ${event.text}`);
      }
      brain.close();
      return;
    }
    case 'sessions': {
      const player = positional[0] ?? usage('sessions needs a player');
      const brain = await open(player);
      for (const session of await brain.sessions()) {
        console.log(`${session.id} · ${session.scenario ?? '?'} · turns ${session.turns ?? '?'} · ${session.outcome ?? 'unfinished'}`);
      }
      brain.close();
      return;
    }
    case 'graph': {
      const player = positional[0] ?? usage('graph needs a player');
      const brain = await open(player);
      console.log(JSON.stringify(await brain.graph(Number(flags.get('limit') ?? 200)), null, flags.get('compact') === 'true' ? 0 : 2));
      brain.close();
      return;
    }
    case 'stats': {
      const player = positional[0] ?? usage('stats needs a player');
      const brain = await open(player);
      console.log(JSON.stringify(await brain.stats(), null, 2));
      brain.close();
      return;
    }
    default:
      usage(command ? `unknown command ${command}` : undefined);
  }
}

/**
 * Turn a CNA game record into events and a session. The record already carries
 * decisions, refusals and the engine's event log, which is exactly the L2 shape:
 * one row per thing that happened, with the decision as its reference.
 */
export async function importRecord(brain: Brain, text: string): Promise<{ session: string; events: number }> {
  const record = JSON.parse(text) as {
    seed?: number;
    scenario?: string;
    turns?: number;
    winner?: string | null;
    decisions?: Decision[];
    events?: EngineEvent[];
  };
  // A record names the session it was played in. Falling back to scenario+seed
  // would make two runs of the same seed share one memory, which is exactly the
  // collision the run id exists to prevent.
  const sessionId =
    (record as { session?: string }).session ??
    `${(record.scenario ?? 'game').toLowerCase().replace(/[^a-z0-9]+/g, '-')}-${record.seed ?? 0}`;
  brain.startSession({ id: sessionId, scenario: record.scenario, seed: record.seed });

  const rows: EventRow[] = [];
  let seq = 0;
  const push = (row: Omit<EventRow, 'seq'>) => rows.push({ seq: seq++, ...row });

  for (const decision of record.decisions ?? []) {
    const side = decision.side ?? '?';
    const turn = decision.turn ?? null;
    for (const rejected of decision.rejected ?? []) {
      push({
        kind: 'refusal',
        turn,
        side,
        text: `${side} tried ${describeAction(rejected.action)} and the rules refused it: ${rejected.error}`,
        ref: rejected.code ?? null,
      });
    }
    if (decision.ended_turn) {
      push({ kind: 'turn', turn, side, text: `${side} ended the turn${decision.implicit ? ' (forced by the engine)' : ''}` });
    }
  }
  for (const event of record.events ?? []) {
    const rendered = renderEvent(event);
    if (rendered) push(rendered);
  }

  // Label every row with its Game-Turn. The live harness writes "Game-Turn 19 ..."
  // on each row it records, and an unlabelled import cannot answer a question
  // that names a week: the row is there, the identifier that finds it is not.
  const labelled = rows.map((row) => ({
    ...row,
    text: typeof row.turn === 'number' ? `Game-Turn ${row.turn} | ${row.text}` : row.text,
  }));
  const written = brain.appendEvents(sessionId, labelled);

  // One episode per game-turn: the graph's unit of "what happened", pointing at
  // the events above. Without this the brain would be text-search only.
  const turns = new Map<number, EventRow[]>();
  for (const row of labelled) {
    if (typeof row.turn !== 'number') continue;
    const bucket = turns.get(row.turn) ?? [];
    bucket.push(row);
    turns.set(row.turn, bucket);
  }
  const engineEvents = (record.events ?? []) as DigestEvent[];
  for (const [turn, bucket] of [...turns.entries()].sort((a, b) => a[0] - b[0])) {
    const interesting = bucket.filter((row) => /refusal|eliminat|victory|convoy|evaporation/.test(row.kind));
    const narrative = [...interesting, ...bucket]
      .slice(0, 6)
      .map((row) => row.text)
      .join(' · ');
    // The arithmetic comes first and survives verbatim: an episode that says
    // "a convoy arrived" cannot answer "how much tonnage came ashore".
    const digest = renderDigest(digestTurn(engineEvents, turn));
    // Anchors, not claims: the units and hexes that turn was actually about. This
    // is what lets recall start from what is in play rather than from word overlap.
    const entities = new Set<string>();
    for (const row of bucket) {
      for (const match of row.text.matchAll(/unit (\d+)/g)) entities.add(`unit/${match[1]}`);
      for (const match of row.text.matchAll(/(\d{1,3}),(\d{1,3})/g)) entities.add(`hex/${match[1]},${match[2]}`);
      if (entities.size >= 16) break;
    }
    await brain.writeEpisodeEmbedded({
      sessionId,
      id: `${sessionId}/t${turn}`,
      kind: 'turn',
      at: turnDate(turn),
      seq: bucket[0].seq,
      turn,
      text: narrative ? `${digest} ${narrative}` : digest,
      entities: [...entities].slice(0, 16),
    });
  }

  brain.endSession(sessionId, { outcome: record.winner ?? 'draw', turns: record.turns });
  return { session: sessionId, events: written };
}

/** Game-Turn 1 of the imported scenarios is September 1940; a turn is a week. */
function turnDate(turn: number): string {
  const start = Date.UTC(1940, 8, 1);
  return new Date(start + Math.max(0, turn - 1) * 7 * 86_400_000).toISOString();
}

interface Decision {
  side?: string;
  turn?: number;
  ended_turn?: boolean;
  implicit?: boolean;
  rejected?: { action?: unknown; error?: string; code?: string }[];
}

type DigestEvent = import('./digest.ts').DigestEvent;

interface EngineEvent {
  type: string;
  turn?: number;
  side?: string;
  [key: string]: unknown;
}

function describeAction(action: unknown): string {
  if (!action || typeof action !== 'object') return 'an action';
  const record = action as Record<string, unknown>;
  const type = String(record.type ?? '?');
  const unit = record.unit ?? record.attacker ?? record.squadron;
  const path = Array.isArray(record.path) ? record.path : undefined;
  const target = record.target;
  const hex = (value: unknown) =>
    value && typeof value === 'object' ? `${(value as { q?: number }).q},${(value as { r?: number }).r}` : '?';
  if (type === 'move' && path) return `move unit ${unit} ${path.map(hex).join('→')}`;
  if (type === 'attack') return `attack unit ${target} with unit ${unit}`;
  if (type === 'airRecon') return `recon ${hex(target)} with squadron ${unit}`;
  if (type === 'bomb') return `bomb ${hex(target)} with squadron ${unit}`;
  return type;
}

function renderEvent(event: EngineEvent): Omit<EventRow, 'seq'> | undefined {
  const turn = typeof event.turn === 'number' ? event.turn : null;
  const side = typeof event.side === 'string' ? event.side : null;
  const hex = (value: unknown) =>
    value && typeof value === 'object' ? `${(value as { q?: number }).q},${(value as { r?: number }).r}` : '?';
  const text = (() => {
    switch (event.type) {
      case 'convoy':
        return `Axis convoy delivered ${event.tons} tons`;
      case 'evaporation':
        return `${event.subject} lost ${event.amount} fuel to evaporation (${event.rate_percent}%)`;
      case 'pasta':
        return `${event.name}: ${event.note}`;
      case 'supply':
        return `${event.name} is ${event.status}`;
      case 'move':
        return `unit ${event.unit} moved ${hex(event.from)}→${hex(event.to)} (${event.mp_spent} mp, ${event.fuel_spent} fuel)`;
      case 'attack':
        return `unit ${event.attacker} attacked ${event.defender} at ${event.odds_numerator}:${event.odds_denominator} → ${event.result} (losses ${event.attacker_losses}/${event.defender_losses})`;
      case 'retreat':
        return `unit ${event.unit} retreated ${hex(event.from)}→${hex(event.to)}`;
      case 'elimination':
        return `${event.name} was destroyed`;
      case 'airRecon':
        return `recon of ${hex(event.target)} revealed ${(event.revealed as unknown[] | undefined)?.length ?? 0} units`;
      case 'bomb':
        return `bombing of ${hex(event.target)} cost ${event.supply_hit} supply${event.intercepted ? ', intercepted' : ''}`;
      case 'airCombat':
        return `air combat: ${event.attacker} vs ${event.defender} (losses ${event.attacker_losses}/${event.defender_losses})`;
      case 'reinforcement':
        return `${event.name} arrived at ${hex(event.hex)}`;
      case 'illegalAction':
        return `illegal action refused: ${event.error}`;
      case 'victory':
        return `${event.side} won`;
      case 'gameOver':
        return 'the game ended';
      default:
        return undefined;
    }
  })();
  if (!text) return undefined;
  return { kind: event.type, turn, side, text };
}

main().catch((error) => {
  console.error(error instanceof Error ? error.message : error);
  // A failed command must still close its store: otherwise the write-ahead log is
  // left beside the database and the next reader sees a store mid-flight.
  for (const brain of openBrains) {
    try {
      brain.close();
    } catch {
      // nothing useful to say about a store that would not close
    }
  }
  process.exit(1);
});
