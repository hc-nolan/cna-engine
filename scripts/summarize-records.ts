#!/usr/bin/env node
/**
 * Turn a directory of game records into the table the submission needs.
 *
 * Reads record v2 files anywhere under eval/ and prints per-arm aggregates:
 * wins by side, refusals (how often the agent proposed something illegal), how
 * many events a game produced, and how many decisions it took. Then a per-game
 * table, because within an arm the first game is played by a blank brain and
 * later ones by a brain that remembers them — the learning curve is the point.
 *
 * Also writes <root>/summary.md, which is the thing worth committing.
 */

import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

interface Record {
  version?: number;
  scenario?: string;
  seed?: number;
  turns?: number;
  winner?: string | null;
  allied?: { name?: string };
  axis?: { name?: string };
  decisions?: { side?: string; rejected?: unknown[] }[];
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

  // Two layouts are in use: eval/<arm>/game_N.json (one run per arm, players kept
  // across it) and eval/<arm>/<seed>/game_N.json (one run per seed). Walk, and do
  // not assume which one is on disk.
  for (const file of recordFiles(root)) {
    const relative = file.slice(root.length + 1).split('/');
    if (relative.length < 2) continue;
    const arm = relative[0];
    const record = JSON.parse(readFileSync(file, 'utf8')) as Record;
    const refusals = (record.decisions ?? []).reduce(
      (total, decision) => total + (decision.rejected?.length ?? 0),
      0,
    );
    rows.push({
      arm,
      seed: String(record.seed ?? relative[relative.length - 2] ?? '?'),
      scenario: record.scenario ?? '?',
      turns: record.turns ?? 0,
      winner: record.winner ?? 'unfinished',
      refusals,
      illegalEvents: (record.events ?? []).filter((event) => /illegal/i.test(event.type)).length,
      events: (record.events ?? []).length,
      decisions: (record.decisions ?? []).length,
    });
  }

  if (rows.length === 0) {
    console.error(`no records under ${root}`);
    process.exit(1);
  }

  rows.sort((a, b) => a.arm.localeCompare(b.arm) || Number(a.seed) - Number(b.seed));

  const arms = [...new Set(rows.map((row) => row.arm))];
  const summary = arms.map((arm) => {
    const mine = rows.filter((row) => row.arm === arm);
    const wins = new Map<string, number>();
    for (const row of mine) wins.set(row.winner, (wins.get(row.winner) ?? 0) + 1);
    return [
      arm,
      String(mine.length),
      [...wins.entries()].map(([side, count]) => `${side} ${count}`).join(', '),
      mean(mine.map((row) => row.refusals)).toFixed(2),
      mean(mine.map((row) => row.illegalEvents)).toFixed(2),
      mean(mine.map((row) => row.events)).toFixed(1),
      mean(mine.map((row) => row.decisions)).toFixed(1),
    ];
  });

  const lines = [
    '| arm | games | wins | refusals/game | illegal events/game | events/game | decisions/game |',
    '| --- | --- | --- | --- | --- | --- | --- |',
    ...summary.map((cells) => `| ${cells.join(' | ')} |`),
    '',
    '| arm | seed | winner | refusals | illegal events | events | decisions |',
    '| --- | --- | --- | --- | --- | --- | --- |',
    ...rows.map(
      (row) =>
        `| ${row.arm} | ${row.seed} | ${row.winner} | ${row.refusals} | ${row.illegalEvents} | ${row.events} | ${row.decisions} |`,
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

function recordFiles(path: string, found: string[] = []): string[] {
  let entries: string[];
  try {
    entries = readdirSync(path);
  } catch {
    return found;
  }
  for (const entry of entries.sort()) {
    if (entry === 'node_modules' || entry.startsWith('.')) continue;
    const full = join(path, entry);
    if (statSync(full).isDirectory()) recordFiles(full, found);
    else if (entry.endsWith('.json') && !entry.startsWith('live_') && entry !== 'summary.md') found.push(full);
  }
  return found;
}

main();
