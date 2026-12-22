#!/usr/bin/env node
/**
 * Put the committed records into the league.
 *
 * The league is normally written by the harness as each game ends, but a record
 * that was played before the league existed (or while the service was down) is
 * still a game with a result and a player. This reads `MEMORY_DEMO_RECORDS`,
 * takes each record's own `memory` block, and posts it. It is idempotent: the
 * league keys a game by its id, so a second run changes nothing.
 *
 *   node scripts/backfill-league.ts [--url $MEMORY_URL]
 */
import { required } from '../src/env.ts';
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';

const args = process.argv.slice(2);
const at = args.indexOf('--url');
const url = (at >= 0 ? args[at + 1] : undefined) ?? required('MEMORY_URL');
const dir = process.env.MEMORY_DEMO_RECORDS ?? 'stores/records';

interface Seat {
  side: string;
  player: string;
  mode?: string;
  result?: string;
  orders?: number;
  refused?: number;
  recalls?: number;
  blocks?: number;
}

interface Record {
  scenario?: string;
  seed?: number;
  turns?: number;
  winner?: string | null;
  session?: string;
  memory?: (Seat & { reflection?: { procedures?: number; doctrines?: number; facts?: number } })[];
  decisions?: { proposed?: unknown[]; rejected?: unknown[] }[];
}

if (!existsSync(dir)) {
  console.error(`no records directory at ${dir}`);
  process.exit(1);
}

let posted = 0;
let skipped = 0;
for (const name of readdirSync(dir).filter((entry) => entry.endsWith('.json')).sort()) {
  const record = JSON.parse(readFileSync(join(dir, name), 'utf8')) as Record;
  if (!Array.isArray(record.memory) || record.memory.length === 0) {
    skipped += 1;
    continue;
  }
  const orders = (record.decisions ?? []).reduce((n, d) => n + (d.proposed?.length ?? 0), 0);
  const refused = (record.decisions ?? []).reduce((n, d) => n + (d.rejected?.length ?? 0), 0);
  const id = `${record.scenario ?? 'game'}:${record.seed ?? 0}:${record.session ?? name}`.toLowerCase().replace(/[^a-z0-9:.-]+/g, '-');
  const players = record.memory.map((seat) => ({
    player: seat.player,
    side: seat.side,
    orders: seat.orders ?? orders,
    refused: seat.refused ?? refused,
    mode: seat.mode,
    recalls: seat.recalls ?? 0,
    blocks: seat.blocks ?? 0,
    learned:
      (seat.reflection?.procedures ?? 0) + (seat.reflection?.doctrines ?? 0) + (seat.reflection?.facts ?? 0),
  }));
  const response = await fetch(`${url}/v1/league/result`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      id,
      scenario: record.scenario ?? 'game',
      seed: record.seed ?? 0,
      turns: record.turns ?? 0,
      winner: record.winner ?? null,
      players,
    }),
  });
  if (!response.ok) {
    console.error(`${name}: HTTP ${response.status} ${await response.text()}`);
    continue;
  }
  posted += 1;
  console.log(`${name}: ${players.map((p) => `${p.player} (${p.side})`).join(' vs ')}`);
}

console.log(`posted ${posted}, skipped ${skipped} (no memory block)`);
