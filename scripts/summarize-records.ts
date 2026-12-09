#!/usr/bin/env node
/**
 * Turn a directory of game records into the table the submission needs.
 *
 * Reads eval/<arm>/<seed>/game_*.json (record v2) and prints per-arm aggregates:
 * wins by side, refusals (how often the agent proposed something illegal), how
 * many events it produced, and how much of the map either side held at the end.
 * Also writes eval/summary.md, which is the thing worth committing.
 *
 * No memory of its own: the records are the record.
 */

import { readdirSync, readFileSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';

interface Record {
  version?: number;
  scenario?: string;
  seed?: number;
  turns?: number;
  winner?: string | null;
  final_state_hash?: string;
  allied?: { name?: string };
  axis?: { name?: string };
  decisions?: { side?: string; rejected?: unknown[]; ended_turn?: boolean; implicit?: boolean }[];
  events?: { type: string }[];
}

interface Row {
  arm: string;
  seed: string;
  scenario: string;
  turns: number;
  winner: string;
  refusals: number;
  illegalEvents: number;
  events: number;
  decisions: number;
}

function main(): void {
  const root = process.argv[2] ?? 'eval';
  const rows: Row[] = [];
  for (const arm of sortedDirectories(root)) {
    for (const seed of sortedDirectories(join(root, arm))) {
      for (const file of recordFiles(join(root, arm, seed))) {
        const record = JSON.parse(readFileSync(join(root, arm, seed, file), 'utf8')) as Record;
        const refusals = (record.decisions ?? []).reduce((total, decision) => total + (decision.rejected?.length ?? 0), 0);
        const illegalEvents = (record.events ?? []).filter((event) => /illegal/i.test(event.type)).length;
        rows.push({
          arm,
          seed,
          scenario: record.scenario ?? '?',
          turns: record.turns ?? 0,
          winner: record.winner ?? 'unfinished',
          refusals,
          illegalEvents,
          events: (record.events ?? []).length,
          decisions: (record.decisions ?? []).length,
        });
      }
    }
  }

  if (rows.length === 0) {
    console.error(`no records under ${root}`);
    process.exit(1);
  }

  const arms = [...new Set(rows.map((row) => row.arm))];
  const summary = arms.map((arm) => {
    const mine = rows.filter((row) => row.arm === arm);
    const wins = new Map<string, number>();
    for (const row of mine) wins.set(row.winner, (wins.get(row.winner) ?? 0) + 1);
    return {
      arm,
      games: mine.length,
      wins: [...wins.entries()].map(([side, count]) => `${side} ${count}`).join(', '),
      refusals: mean(mine.map((row) => row.refusals)).toFixed(2),
      illegalEvents: mean(mine.map((row) => row.illegalEvents)).toFixed(2),
      events: mean(mine.map((row) => row.events)).toFixed(1),
      decisions: mean(mine.map((row) => row.decisions)).toFixed(1),
    };
  });

  const header = ['arm', 'games', 'wins', 'refusals/game', 'illegal events/game', 'events/game', 'decisions/game'];
  const lines = [
    '| ' + header.join(' | ') + ' |',
    '| ' + header.map(() => '---').join(' | ') + ' |',
    ...summary.map((row) =>
      `| ${row.arm} | ${row.games} | ${row.wins} | ${row.refusals} | ${row.illegalEvents} | ${row.events} | ${row.decisions} |`,
    ),
  ];

  console.log(lines.join('\n'));
  mkdirSync(root, { recursive: true });
  writeFileSync(join(root, 'summary.md'), `${lines.join('\n')}\n`);
  console.error(`wrote ${join(root, 'summary.md')}`);
}

function mean(values: number[]): number {
  return values.length === 0 ? 0 : values.reduce((total, value) => total + value, 0) / values.length;
}

function sortedDirectories(path: string): string[] {
  try {
    return readdirSync(path)
      .filter((entry) => statSync(join(path, entry)).isDirectory())
      .sort((a, b) => (Number(a) || 0) - (Number(b) || 0) || a.localeCompare(b));
  } catch {
    return [];
  }
}

function recordFiles(path: string): string[] {
  try {
    return readdirSync(path)
      .filter((entry) => entry.endsWith('.json') && !entry.startsWith('live_'))
      .sort();
  } catch {
    return [];
  }
}

main();
