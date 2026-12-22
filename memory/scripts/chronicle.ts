#!/usr/bin/env node
/**
 * A chronicle of a finished game: what actually happened, in prose, with the
 * numbers the record holds.
 *
 *   node scripts/chronicle.ts stores/records/campaign-111.json [--out docs/chronicle.md]
 *
 * The shape is deliberate. A single "summarise this game" prompt produces
 * atmosphere and no facts: the model has 5,000 events and no idea which ones
 * mattered. So the record is cut into phases first - the opening, each stretch
 * where the front moved, the convoy crisis, the end - and every phase is handed
 * over with its own numbers, its attacks, its eliminations and its refusals.
 * The model's job is to narrate a paragraph that a reader could check against
 * the table above it, not to invent a war.
 */
import '../src/env.ts';
import { readFileSync, writeFileSync } from 'node:fs';
import { openAiLlm, type Llm } from '../src/llm.ts';
import { secret } from '../src/config.ts';

interface Hex {
  q: number;
  r: number;
}

interface GameEvent {
  type: string;
  turn?: number;
  side?: string;
  unit?: number;
  kind?: string;
  name?: string;
  error?: string;
  action?: { type: string };
  hex?: Hex;
  to?: Hex;
  from?: Hex;
  tons?: number;
  amount?: number;
  target?: number;
  result?: string;
  message?: string;
}

interface Decision {
  turn: number;
  side: string;
  proposed: { type: string }[];
  accepted: { type: string }[];
  rejected: { action?: { type: string }; error?: string }[];
  model_error?: string;
}

interface Record {
  scenario: string;
  seed: number;
  horizon: number;
  turns: number;
  winner: string | null;
  allied: { player?: string; name?: string };
  axis: { player?: string; name?: string };
  illegal_allied: number;
  illegal_axis: number;
  events: GameEvent[];
  decisions: Decision[];
  memory?: { side: string; player: string; mode: string; calls: number; blocks: number }[];
}

const args = process.argv.slice(2);
const path = args.find((a) => !a.startsWith('--'));
if (!path) {
  console.error('usage: chronicle.ts <record.json> [--out <file.md>] [--phases <n>]');
  process.exit(1);
}
const flag = (name: string, fallback?: string) => {
  const at = args.indexOf(`--${name}`);
  return at >= 0 ? args[at + 1] : fallback;
};

const record = JSON.parse(readFileSync(path, 'utf8')) as Record;

const count = <T>(items: T[], key: (item: T) => string | undefined) => {
  const out = new Map<string, number>();
  for (const item of items) {
    const k = key(item);
    if (k) out.set(k, (out.get(k) ?? 0) + 1);
  }
  return [...out.entries()].sort((a, b) => b[1] - a[1]);
};

const perTurn = (turn: number) => record.events.filter((e) => e.turn === turn);
const attacks = (events: GameEvent[]) => events.filter((e) => e.type === 'attack');
const eliminations = (events: GameEvent[]) =>
  events.filter((e) => e.type === 'elimination' || e.type === 'retreat');
const refusals = (events: GameEvent[]) => events.filter((e) => e.type === 'illegalAction');
const convoy = (events: GameEvent[]) => events.filter((e) => e.type === 'convoy');

function tonnage(events: GameEvent[]): number {
  let total = 0;
  for (const event of events) {
    total += event.tons ?? event.amount ?? 0;
  }
  return total;
}

/**
 * Move events carry the unit and its hexes but not the side, so a side's share of
 * the movement is read from the decisions that ordered it. Guessing from the map
 * would put Allied moves on the Axis account whenever a hex changed hands.
 */
function movesBySide(turns: number[]): string {
  const orders = record.decisions.filter((d) => turns.includes(d.turn));
  const bySide = count(
    orders,
    (d) => (d.accepted.some((a) => a.type === 'move') ? d.side : undefined),
  );
  const total = turns.reduce((n, turn) => n + perTurn(turn).filter((e) => e.type === 'move').length, 0);
  if (total === 0) return 'none';
  const split = bySide.map(([side, n]) => `${side} ${n} move orders`).join(', ');
  return `${total} unit-moves${split ? ` (${split})` : ''}`;
}

/** How far the fighting spread: the distinct hexes units moved into. */
function span(turns: number[]): string {
  const into = new Set<string>();
  const from = new Set<string>();
  for (const turn of turns) {
    for (const event of perTurn(turn)) {
      if (event.type !== 'move') continue;
      if (event.to) into.add(`${event.to.q},${event.to.r}`);
      if (event.from) from.add(`${event.from.q},${event.from.r}`);
    }
  }
  if (into.size === 0) return 'no hexes entered';
  return `${from.size} hexes left, ${into.size} entered`;
}

function describePhase(label: string, turns: number[]): string {
  const events = turns.flatMap(perTurn);
  const lines: string[] = [];
  lines.push(`## ${label}`);
  lines.push('');
  lines.push(`Weeks ${turns[0]}–${turns[turns.length - 1]} (${turns.length} turns).`);
  lines.push('');
  const fights = attacks(events);
  const losses = eliminations(events);
  const refused = refusals(events);
  lines.push(`- Movement: ${movesBySide(turns)}; ${span(turns)}`);
  lines.push(
    `- Attacks: ${fights.length}${
      fights.length
        ? ' — ' +
          fights
            .slice(0, 6)
            .map((a) => `week ${a.turn} ${a.side ?? ''} vs ${a.target ?? '?'}${a.result ? ` (${a.result})` : ''}`)
            .join('; ')
        : ''
    }`,
  );
  lines.push(`- Losses and retreats: ${losses.length}${losses.length ? ` — ${count(losses, (e) => e.side).map(([s, n]) => `${s} ${n}`).join(', ')}` : ''}`);
  const shipped = tonnage(convoy(events));
  if (convoy(events).length) {
    lines.push(
      `- Convoy: ${shipped.toFixed(0)} tons landed over ${convoy(events).length} sailings, ${count(convoy(events), (e) => e.side).map(([s, n]) => `${s} ${n}`).join(', ')}`,
    );
  }
  const evaporated = events.filter((e) => e.type === 'evaporation');
  if (evaporated.length) {
    lines.push(`- Evaporation and spoilage: ${evaporated.length} events`);
  }
  if (refused.length) {
    lines.push(
      `- Refused orders: ${refused.length} — ${count(refused, (e) => (e.error ?? '').split(':')[0]).map(([code, n]) => `${code} ${n}`).join(', ')}`,
    );
  }
  return lines.join('\n');
}

/** Cut the game at the turns where something happened, not into equal slices. */
function phases(): { label: string; turns: number[] }[] {
  const wanted = Math.max(2, Math.min(8, Number(flag('phases', '5'))));
  const turns = [...new Set(record.events.map((e) => e.turn).filter((t): t is number => typeof t === 'number'))].sort(
    (a, b) => a - b,
  );
  if (turns.length === 0) return [];
  // Weight a turn by how much happened in it: a quiet week and a week with four
  // assaults and a lost division are not the same unit of story.
  const weight = (turn: number) =>
    1 +
    attacks(perTurn(turn)).length * 3 +
    eliminations(perTurn(turn)).length * 2 +
    refusals(perTurn(turn)).length * 0.5;
  const total = turns.reduce((sum, turn) => sum + weight(turn), 0);
  const target = total / wanted;
  const out: { label: string; turns: number[] }[] = [];
  let current: number[] = [];
  let carried = 0;
  for (const turn of turns) {
    current.push(turn);
    carried += weight(turn);
    if (carried >= target && out.length < wanted - 1) {
      out.push({ label: phaseLabel(out.length, current, wanted), turns: current });
      current = [];
      carried = 0;
    }
  }
  if (current.length) out.push({ label: phaseLabel(out.length, current, wanted), turns: current });
  return out;
}

const ORDINALS = ['The opening', 'Second phase', 'Third phase', 'Fourth phase', 'Fifth phase', 'Sixth phase', 'Seventh phase'];

/**
 * A label that says where you are, not what the phase felt like. Three phases
 * called "The middle game" is a table of contents that cannot be navigated.
 */
function phaseLabel(index: number, turns: number[], wanted: number): string {
  if (index === wanted - 1) return 'The end';
  return ORDINALS[Math.min(index, ORDINALS.length - 1)];
}

function model(): Llm | undefined {
  const baseUrl = process.env.MEMORY_LLM_URL;
  const name = process.env.MEMORY_LLM_MODEL;
  if (!baseUrl || !name) return undefined;
  const headers = JSON.parse(process.env.MEMORY_LLM_HEADERS ?? '{}') as Record<string, string>;
  if (baseUrl.includes('opencode.ai') && !Object.keys(headers).some((h) => h.toLowerCase() === 'x-opencode-session')) {
    headers['x-opencode-session'] = 'memory-chronicle';
  }
  return openAiLlm({
    baseUrl,
    model: name,
    apiKey: secret('MEMORY_LLM_KEY'),
    temperature: 0.4,
    maxTokens: 900,
    headers,
  });
}

const llm = model();
if (!llm) {
  console.error('no model configured: set MEMORY_LLM_URL / MEMORY_LLM_MODEL / MEMORY_LLM_KEY_FILE');
  process.exit(1);
}

const outcome =
  record.winner === null
    ? 'The game ended without a winner.'
    : `${record.winner} won after ${record.turns} weeks.`;
const overall = [
  `Scenario: ${record.scenario}, seed ${record.seed}, horizon ${record.horizon} weeks.`,
  `Result: ${outcome}`,
  `Refused orders: Allied ${record.illegal_allied}, Axis ${record.illegal_axis}.`,
  `Decisions taken: ${record.decisions.length}; model failures: ${record.decisions.filter((d) => d.model_error).length}.`,
  `Attacks: ${attacks(record.events).length}; eliminations: ${record.events.filter((e) => e.type === 'elimination').length}.`,
  `Convoy tonnage landed: ${tonnage(convoy(record.events)).toFixed(0)} tons.`,
].join('\n');

const sections = phases();
const paragraphs: string[] = [];
for (const phase of sections) {
  const brief = describePhase(phase.label, phase.turns);
  const answer = await llm.text(
    'You write the after-action chronicle of a wargame from its record. You are given the ' +
      'numbers for one phase. Write two or three short paragraphs of plain prose narrating that ' +
      'phase: who moved where, what it cost, what broke. Every sentence must be supported by the ' +
      'numbers given. No headings, no bullet lists, no invented names, no second person, no ' +
      'rhetorical questions, and do not mention that you were given a table. Past tense.',
    `${brief}\n\nContext: ${overall}`,
  );
  paragraphs.push(`## ${phase.label}\n\n${answer.trim()}`);
}

const header = [
  `# ${record.scenario}: seed ${record.seed}`,
  '',
  record.memory?.length
    ? `Played by ${record.memory.map((m) => `${m.player} (${m.side}, ${m.mode}, ${m.calls} recalls)`).join(' and ')}.`
    : '',
  '',
  '```',
  overall,
  '```',
  '',
].join('\n');

const body = `${header}${paragraphs.join('\n\n')}\n`;
const out = flag('out', 'docs/chronicle.md')!;
writeFileSync(out, body);
console.log(`wrote ${out} (${body.length} bytes, ${sections.length} phases)`);
