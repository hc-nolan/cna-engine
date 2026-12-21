/**
 * Continuity probe: can a player answer questions about its *own* past game?
 *
 * This is the measurable claim a wargame can support. There is no external
 * standard for "playing CNA well" and cross-game lessons are intransitive, but a
 * 111-turn game produces 5,272 events while the model only ever sees the last
 * dozen - so "what happened in week 20" has a single correct answer that the
 * observation cannot supply and memory can.
 *
 * Items are generated from the finished record, so the ground truth is not a
 * judgement call: which side lost more fuel to evaporation in week 40, how many
 * orders were refused in week 60, why was one refused, what tonnage came ashore.
 * The same model answers each item with no memory, with transcripts, with graph
 * knowledge, and with both; accuracy is scored against the record.
 *
 *   node scripts/continuity-probe.ts --record stores/records/campaign-111.json \
 *     --player engram-axis --url http://127.0.0.1:4319
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { openAiLlm, type Llm } from '../src/llm.ts';

type Side = 'Allied' | 'Axis';
type Mode = 'off' | 'transcript' | 'graph' | 'both';

interface ProbeEvent {
  type: string;
  turn: number;
  side?: Side;
  unit?: number;
  name?: string;
  status?: string;
  amount?: number;
  tons?: number;
  error?: string;
}

interface Record {
  scenario: string;
  seed: number;
  turns: number;
  winner: Side | null;
  /** The memory session the game was played under, when the record names it. */
  session?: string;
  events: ProbeEvent[];
}

export interface Item {
  id: string;
  turn: number;
  kind: string;
  question: string;
  options: string[];
  answer: number;
}

const SIDES: Side[] = ['Allied', 'Axis'];

/** Deterministic shuffle: every condition must see the same letter for the same item. */
function shuffled(item: string, options: string[], answer: string): { options: string[]; answer: number } {
  let state = [...item].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 2147483647, 7) || 7;
  const order = options.map((_, i) => i);
  for (let i = order.length - 1; i > 0; i -= 1) {
    state = (state * 1103515245 + 12345) % 2147483648;
    const j = state % (i + 1);
    [order[i], order[j]] = [order[j], order[i]];
  }
  const scattered = order.map((i) => options[i]);
  return { options: scattered, answer: scattered.indexOf(answer) };
}

/** Unit to side, inferred from the events that name a side alongside a unit. */
function unitSides(record: Record): Map<number, Side> {
  const sides = new Map<number, Side>();
  for (const e of record.events) {
    if (e.unit !== undefined && e.side) sides.set(e.unit, e.side);
  }
  return sides;
}

/** Spread the checkpoints so early, middle and late play are all probed. */
function checkpoints(turns: number, count: number): number[] {
  return Array.from({ length: count }, (_, i) => Math.round(((i + 1) * turns) / (count + 1)));
}

function tally(values: string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const value of values) counts.set(value, (counts.get(value) ?? 0) + 1);
  return counts;
}

/**
 * Four item families, each derivable from the record alone. Options are
 * shuffled with a fixed order per item so every condition sees the same letters.
 */
export function buildItems(record: Record, checkpointCount = 5): Item[] {
  const items: Item[] = [];
  const weeks = checkpoints(record.turns, checkpointCount);

  for (const turn of weeks) {
    const events = record.events.filter((e) => e.turn === turn);
    const at = `week ${turn}`;

    // 1. Evaporation: which side lost more fuel to the desert.
    const evaporated = new Map<Side, number>();
    for (const e of events) {
      if (e.type === 'evaporation' && e.side) evaporated.set(e.side, (evaporated.get(e.side) ?? 0) + (e.amount ?? 0));
    }
    if (evaporated.size === 2) {
      const [a, b] = SIDES.map((s) => [s, evaporated.get(s) ?? 0] as const);
      if (a[1] !== b[1]) {
        const loser = a[1] > b[1] ? a[0] : b[0];
        const scatter = shuffled(`evap-${turn}`, [...SIDES], loser);
        items.push({
          id: `evap-${turn}`,
          turn,
          kind: 'evaporation',
          question: `In ${at}, which side lost more fuel to evaporation?`,
          options: scatter.options,
          answer: scatter.answer,
        });
      }
    }

    // 2. Refusals: how many orders the rules threw out that week.
    const refused = events.filter((e) => e.type === 'illegalAction').length;
    const buckets = ['none', 'one', 'two', 'three or more'];
    const bucket = refused === 0 ? 0 : refused === 1 ? 1 : refused === 2 ? 2 : 3;
    const scatter = shuffled(`refused-${turn}`, buckets, buckets[bucket]);
    items.push({
      id: `refused-${turn}`,
      turn,
      kind: 'refusal count',
      question: `In ${at}, how many orders were refused by the rules?`,
      options: scatter.options,
      answer: scatter.answer,
    });

    // 3. Refusal reason: the code the rules gave, which is the thing a lesson
    //    about that week would have been about.
    const illegal = events.filter((e) => e.type === 'illegalAction' && e.error);
    if (illegal.length > 0) {
      const codes = [...new Set(illegal.map((e) => (e.error ?? '').split(':')[0]))].sort();
      const chosen = codes[0];
      if (codes.length >= 2) {
        const scatter = shuffled(`reason-${turn}`, codes.slice(0, 4), chosen);
        items.push({
          id: `reason-${turn}`,
          turn,
          kind: 'refusal reason',
          question: `In ${at}, orders were refused. Which refusal code appeared?`,
          options: scatter.options,
          answer: scatter.answer,
        });
      }
    }

    // 4. Convoys: tonnage that came ashore that week.
    const convoys = events.filter((e) => e.type === 'convoy' && typeof e.tons === 'number');
    if (convoys.length > 0) {
      const tons = convoys.reduce((n, e) => n + (e.tons ?? 0), 0);
      const distractors = [Math.round(tons * 0.5), Math.round(tons * 1.5), Math.round(tons * 2)];
      const options = [tons, ...distractors].map((n) => `${n.toLocaleString('en-US')} tons`);
      const scatter = shuffled(`convoy-${turn}`, options, options[0]);
      items.push({
        id: `convoy-${turn}`,
        turn,
        kind: 'convoy tonnage',
        question: `In ${at}, how much tonnage arrived by sea convoy?`,
        options: scatter.options,
        answer: scatter.answer,
      });
    }

    // 5. Supply: which unit spent the week out of supply, when one clearly did.
    const out = tally(events.filter((e) => e.type === 'supply' && e.status === 'outOfSupply').map((e) => e.name ?? `unit ${e.unit}`));
    const fed = tally(events.filter((e) => e.type === 'supply' && e.status === 'inSupply').map((e) => e.name ?? `unit ${e.unit}`));
    const starved = [...out.entries()].filter(([name, n]) => n >= 2 && !fed.has(name)).sort((a, b) => b[1] - a[1]);
    if (starved.length > 0 && fed.size > 0) {
      const [name] = starved[0];
      const others = [...fed.keys()].filter((n) => n !== name).slice(0, 3);
      if (others.length === 3) {
        const scatter = shuffled(`supply-${turn}`, [name, ...others], name);
        items.push({
          id: `supply-${turn}`,
          turn,
          kind: 'supply',
          question: `In ${at}, which unit was out of supply for the whole week?`,
          options: scatter.options,
          answer: scatter.answer,
        });
      }
    }
    // 6. Movement: which side was busier on the map that week.
    const sides = unitSides(record);
    const moves = new Map<Side, number>();
    for (const e of events) {
      if (e.type !== 'move' || e.unit === undefined) continue;
      const side = sides.get(e.unit);
      if (side) moves.set(side, (moves.get(side) ?? 0) + 1);
    }
    if (moves.size === 2 && (moves.get('Allied') ?? 0) !== (moves.get('Axis') ?? 0)) {
      const busier = (moves.get('Allied') ?? 0) > (moves.get('Axis') ?? 0) ? 'Allied' : 'Axis';
      const scatter = shuffled(`moves-${turn}`, [...SIDES], busier);
      items.push({
        id: `moves-${turn}`,
        turn,
        kind: 'movement',
        question: `In ${at}, which side made more moves on the map?`,
        options: scatter.options,
        answer: scatter.answer,
      });
    }

    // 7. Losses: which unit left the map that week.
    const lost = events.filter((e) => e.type === 'elimination' && e.name);
    if (lost.length > 0) {
      const name = lost[0].name as string;
      const pool = [...new Set(record.events.map((e) => e.name).filter((n): n is string => !!n && n !== name))];
      if (pool.length >= 3) {
        const distractors = pool.slice(0, 3);
        const scatter = shuffled(`lost-${turn}`, [name, ...distractors], name);
        items.push({
          id: `lost-${turn}`,
          turn,
          kind: 'losses',
          question: `In ${at}, which unit was eliminated?`,
          options: scatter.options,
          answer: scatter.answer,
        });
      }
    }
  }
  return items;
}

interface Condition {
  mode: Mode;
  label: string;
}

const CONDITIONS: Condition[] = [
  { mode: 'off', label: 'no memory' },
  { mode: 'transcript', label: 'transcripts' },
  { mode: 'graph', label: 'graph' },
  { mode: 'both', label: 'both' },
];

/** Ask the memory service what it remembers about this question. */
async function recallBlock(
  url: string,
  player: string,
  mode: Mode,
  query: string,
  session?: string,
): Promise<string> {
  if (mode === 'off') return '';
  const response = await fetch(`${url.replace(/\/$/, '')}/v1/${encodeURIComponent(player)}/recall`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    // Scoped to the game being asked about: "week 19" exists in every game this
    // player has ever played, so an unscoped question is answered from whichever
    // game ranks highest.
    body: JSON.stringify({ query, mode, limit: 8, session }),
  });
  if (!response.ok) return '';
  const body = (await response.json()) as { block?: string };
  return body.block ?? '';
}

const LETTERS = ['A', 'B', 'C', 'D'];

async function answer(llm: Llm, item: Item, memory: string): Promise<number> {
  const options = item.options.map((o, i) => `${LETTERS[i]}. ${o}`).join('\n');
  const system =
    'You are a wargame player being quizzed about a game you played. Answer with a single letter and nothing else. ' +
    'If you do not know, still answer with your best guess.';
  const user = [
    memory.trim() ? `WHAT YOU REMEMBER\n${memory.trim()}\n` : '',
    `QUESTION: ${item.question}`,
    options,
    'ANSWER:',
  ]
    .filter(Boolean)
    .join('\n');
  const text = await llm.text(system, user);
  const letter = text.trim().toUpperCase().match(/[ABCD]/)?.[0] ?? '';
  return LETTERS.indexOf(letter);
}

function parseArgs(argv: string[]) {
  const args: Record<string, string> = {};
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i]?.replace(/^--/, '');
    if (key) args[key] = argv[i + 1] ?? '';
  }
  return args;
}

if (import.meta.main) {
  const args = parseArgs(process.argv.slice(2));
  const recordPath = args.record;
  const player = args.player;
  if (!recordPath || !player) {
    console.error('usage: continuity-probe.ts --record <game.json> --player <id> [--url http://127.0.0.1:4319] [--checkpoints 5] [--out file.json]');
    process.exit(2);
  }
  const url = args.url ?? 'http://127.0.0.1:4319';
  const record = JSON.parse(readFileSync(recordPath, 'utf8')) as Record;
  const items = buildItems(record, Number(args.checkpoints ?? 5));
  // The record names its own session; older records only had scenario+seed, and
  // a replay of the same seed now gets a different id, so guessing is a last
  // resort rather than the rule.
  const sessionId =
    args.session ??
    record.session ??
    `${record.scenario
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')}--${record.seed}`;

  const baseUrl = process.env.ENGRAM_LLM_URL;
  const model = process.env.ENGRAM_LLM_MODEL ?? 'glm-5.3-flash';
  const keyFile = process.env.ENGRAM_LLM_KEY_FILE;
  if (!baseUrl || !keyFile) {
    console.error('ENGRAM_LLM_URL and ENGRAM_LLM_KEY_FILE must be set (same as the service)');
    process.exit(2);
  }
  const llm = openAiLlm({
    baseUrl,
    apiKey: readFileSync(keyFile, 'utf8').trim(),
    model,
    temperature: 0,
    maxTokens: 2000,
    // A single letter is the whole answer; deliberation only burns the budget.
    reasoningEffort: process.env.ENGRAM_LLM_REASONING ?? 'minimal',
    headers: JSON.parse(process.env.ENGRAM_LLM_HEADERS ?? '{}') as Record<string, string>,
  });

  console.log(`${items.length} items over ${record.turns} turns, player ${player}, model ${model}\n`);
  const results: Array<{ condition: string; kind: string; correct: boolean; recalled: number; answered: string }> = [];
  for (const condition of CONDITIONS) {
    let correct = 0;
    const byKind = new Map<string, { n: number; ok: number }>();
    for (const item of items) {
      const memory = await recallBlock(url, player, condition.mode, item.question, sessionId);
      const chosen = await answer(llm, item, memory);
      const ok = chosen === item.answer;
      if (ok) correct += 1;
      const bucket = byKind.get(item.kind) ?? { n: 0, ok: 0 };
      bucket.n += 1;
      bucket.ok += ok ? 1 : 0;
      byKind.set(item.kind, bucket);
      results.push({
        condition: condition.label,
        kind: item.kind,
        correct: ok,
        recalled: memory.length,
        answered: LETTERS[chosen] ?? '?',
      });
    }
    const detail = [...byKind.entries()].map(([kind, b]) => `${kind} ${b.ok}/${b.n}`).join(', ');
    console.log(`${condition.label.padEnd(11)} ${correct}/${items.length}  (${detail})`);
  }

  if (args.out) {
    writeFileSync(args.out, JSON.stringify({ record: recordPath, player, model, sessionId, items, results }, null, 2));
    console.log(`\nwrote ${args.out}`);
  }
}
