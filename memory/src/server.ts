/**
 * Memory over HTTP, so a harness in any language can use it. The Rust CNA
 * harness is one such client; a coding agent's shell is another.
 *
 * Binds to 127.0.0.1 by default: this serves one person's memory, not the world.
 * Set MEMORY_HOST=0.0.0.0 deliberately when a container needs it.
 */

import { required } from './env.ts';
import { randomUUID } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { extname, join, resolve } from 'node:path';
import { Brain } from './brain.ts';
import { secret } from './config.ts';
import { hashingEmbedder, localEmbedder, openAiEmbedder, type Embedder } from './embed.ts';
import { inspectorHtml } from './inspector.ts';
import { League, resultFor, type GameResult, type Side } from './league.ts';
import { Transcripts } from './transcripts.ts';
import { openAiLlm, type Llm } from './llm.ts';

const ROOT = process.env.MEMORY_ROOT ?? resolve(import.meta.dirname, '../../players');

let LEAGUE: League | null = null;
function league(): League {
  LEAGUE ??= League.open(join(ROOT, 'league.rl'));
  return LEAGUE;
}
const REPO = resolve(import.meta.dirname, '..');
const DEMO = join(REPO, 'demo');
/** The record the demo replays when nothing is chosen; any v2 record works. */
const DEMO_RECORD = process.env.MEMORY_DEMO_RECORD ?? join(REPO, 'stores/records/compass-3.json');
/** Where the demo looks for other games to offer. */
const DEMO_RECORDS = process.env.MEMORY_DEMO_RECORDS ?? join(REPO, 'stores/records');
const HOST = process.env.MEMORY_HOST ?? '127.0.0.1';

/**
 * The games the demo can replay. Read once per file change: a campaign record is
 * 1.5 MB and the page asks for this list on every load.
 */
interface RecordEntry {
  id: string;
  title: string;
  /** The memory session the game was played under, when the record names it. */
  session?: string;
  scenario: string;
  seed: number;
  turns: number;
  winner: string | null;
  events: number;
  decisions: number;
  players: string[];
  /** Who actually played each side, and with what memory: the label that tells
   *  two runs of one seed apart, and the players this game's memory belongs to. */
  seats?: { side: string; player: string; mode: string }[];
}

const recordCache = new Map<string, { at: number; entry: RecordEntry }>();

function listRecords(): RecordEntry[] {
  if (!existsSync(DEMO_RECORDS)) return [];
  return readdirSync(DEMO_RECORDS)
    .filter((name) => name.endsWith('.json'))
    .map((name) => {
      const path = join(DEMO_RECORDS, name);
      const at = statSync(path).mtimeMs;
      const cached = recordCache.get(name);
      if (cached && cached.at === at) return cached.entry;
      try {
        const record = JSON.parse(readFileSync(path, 'utf8')) as {
          scenario?: string;
          seed?: number;
          turns?: number;
          horizon?: number;
          winner?: string | null;
          events?: unknown[];
          decisions?: unknown[];
          allied?: { name?: string };
          axis?: { name?: string };
          memory?: { side?: string; player?: string; mode?: string }[];
        };
        if (!Array.isArray(record.events) || typeof record.seed !== 'number') return undefined;
        const entry: RecordEntry = {
          id: name,
          title: `${record.scenario ?? 'game'} — seed ${record.seed ?? 0}`,
          scenario: record.scenario ?? 'game',
          seed: record.seed ?? 0,
          turns: record.turns ?? record.horizon ?? 0,
          winner: record.winner ?? null,
          events: record.events?.length ?? 0,
          decisions: record.decisions?.length ?? 0,
          session: (record as { session?: string }).session,
          players: [record.allied?.name, record.axis?.name].filter((n): n is string => Boolean(n)),
          seats: (record.memory ?? [])
            .filter((seat) => seat.side && seat.player)
            .map((seat) => ({
              side: seat.side as string,
              player: seat.player as string,
              mode: seat.mode ?? 'none',
            })),
        };
        recordCache.set(name, { at, entry });
        return entry;
      } catch {
        return undefined;
      }
    })
    .filter((entry): entry is RecordEntry => Boolean(entry))
    .sort((a, b) => b.turns - a.turns || a.id.localeCompare(b.id));
}

/**
 * Every player with a store on disk, not only the ones this process has opened.
 * `/v1/players` used to list the in-memory map, so a fresh daemon claimed there
 * were no players at all until someone happened to recall from one.
 */
/** Players on disk, the most recently played first. */
function playersByActivity(): string[] {
  const players = listPlayers();
  const when = (player: string) => {
    try {
      return statSync(join(ROOT, player, 'graph.rl')).mtimeMs;
    } catch {
      return 0;
    }
  };
  const ordered = [...players].sort((a, b) => when(b) - when(a) || a.localeCompare(b));
  return ordered.length > 0 ? ordered : [...brains.keys()];
}

function listPlayers(): string[] {
  const onDisk = existsSync(ROOT)
    ? readdirSync(ROOT, { withFileTypes: true })
        .filter((entry) => entry.isDirectory() && existsSync(join(ROOT, entry.name, 'graph.rl')))
        .map((entry) => entry.name)
    : [];
  return [...new Set([...onDisk, ...brains.keys()])].sort();
}

/** One brain per player, opened on first use. */
const brains = new Map<string, Brain>();

export function parseFloor(value: string | undefined): number | undefined {
  if (!value) return undefined;
  const floor = Number(value);
  if (!(floor >= 0 && floor <= 1)) throw new Error(`MEMORY_EMBED_FLOOR must be between 0 and 1, got ${value}`);
  return floor;
}

export async function embedderFromEnv(): Promise<Embedder | undefined> {
  const kind = (process.env.MEMORY_EMBED ?? 'none').toLowerCase();
  if (kind === 'none' || kind === 'off') return undefined;
  if (kind === 'hash') return hashingEmbedder(Number(process.env.MEMORY_EMBED_DIM ?? 256));
  if (kind === 'local') {
    try {
      return await localEmbedder({ model: process.env.MEMORY_EMBED_MODEL });
    } catch (error) {
      console.warn(`memory: local embedder unavailable (${error instanceof Error ? error.message : error}); falling back to hashing`);
      return hashingEmbedder(Number(process.env.MEMORY_EMBED_DIM ?? 256));
    }
  }
  if (kind === 'openai') {
    const baseUrl = process.env.MEMORY_EMBED_URL;
    const model = process.env.MEMORY_EMBED_MODEL;
    if (!baseUrl || !model) throw new Error('MEMORY_EMBED=openai needs MEMORY_EMBED_URL and MEMORY_EMBED_MODEL');
    return openAiEmbedder({
      baseUrl,
      model,
      dim: Number(process.env.MEMORY_EMBED_DIM ?? 1024),
      apiKey: secret('MEMORY_EMBED_KEY'),
      relevanceFloor: parseFloor(process.env.MEMORY_EMBED_FLOOR),
      // A single-quoted .env value keeps `\n` as two characters.
      queryPrefix: process.env.MEMORY_EMBED_QUERY_PREFIX?.replaceAll('\\n', '\n'),
    });
  }
  throw new Error(`unknown MEMORY_EMBED ${kind} (use none|hash|local|openai)`);
}

export function llmFromEnv(): Llm | undefined {
  const baseUrl = process.env.MEMORY_LLM_URL;
  const model = process.env.MEMORY_LLM_MODEL;
  if (!baseUrl || !model) return undefined;
  const headers: Record<string, string> = { ...parseHeaders(process.env.MEMORY_LLM_HEADERS) };
  // OpenCode's gateway refuses a request it cannot route to a session, and it is
  // the cheapest way to reach the model this project was developed against.
  if (baseUrl.includes('opencode.ai') && !Object.keys(headers).some((name) => name.toLowerCase() === 'x-opencode-session')) {
    headers['x-opencode-session'] = `memory-${randomUUID()}`;
  }
  return openAiLlm({
    baseUrl,
    model,
    apiKey: secret('MEMORY_LLM_KEY'),
    temperature: Number(process.env.MEMORY_LLM_TEMPERATURE ?? 0),
    headers,
  });
}

function parseHeaders(raw: string | undefined): Record<string, string> {
  if (!raw) return {};
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (typeof parsed !== 'object' || parsed === null) return {};
    return Object.fromEntries(Object.entries(parsed as Record<string, unknown>).map(([key, value]) => [key, String(value)]));
  } catch {
    return {};
  }
}

export function brainFor(player: string): Brain {
  const existing = brains.get(player);
  if (existing) return existing;
  const created = Brain.open({ root: ROOT, player, embedder: EMBEDDER, llm: LLM });
  brains.set(player, created);
  return created;
}

const EMBEDDER = await embedderFromEnv();
const LLM = llmFromEnv();

const LOG_REQUESTS = process.env.MEMORY_LOG_REQUESTS === '1';

export function createMemoryServer() {
  return createServer(async (request, response) => {
    const started = Date.now();
    if (LOG_REQUESTS) {
      // A run's value is easier to argue with a log of what the brain was asked.
      response.on('finish', () => {
        console.error(`memory ${request.method} ${request.url} ${response.statusCode} ${Date.now() - started}ms`);
      });
    }
    try {
      await route(request, response);
    } catch (error) {
      send(response, 500, { error: error instanceof Error ? error.message : String(error) });
    }
  });
}

async function route(request: IncomingMessage, response: ServerResponse): Promise<void> {
  const url = new URL(request.url ?? '/', `http://${request.headers.host ?? 'localhost'}`);
  const parts = url.pathname.split('/').filter(Boolean);

  if (url.pathname === '/' || url.pathname === '/index.html') {
    // Every player on disk, most recently written first: the inspector opens on
    // the brain that was last played, not on whichever empty store sorts first.
    // `brains` alone only knows what this process has opened, which on a fresh
    // daemon is nothing - the page then showed an empty graph and read as broken.
    return sendHtml(response, 200, inspectorHtml(playersByActivity()));
  }
  // The demo app: a replay of a real game with the brain's recall beside it.
  // Served from the same origin as the API so the page needs no CORS and no
  // second process: `memory serve` then open /demo.
  if (url.pathname === '/demo' || url.pathname === '/demo/') {
    return sendFile(response, join(DEMO, 'index.html'));
  }
  if (url.pathname === '/demo/data/records.json') {
    return send(response, 200, { records: listRecords() });
  }
  if (url.pathname.startsWith('/demo/data/record/')) {
    const name = decodeURIComponent(url.pathname.slice('/demo/data/record/'.length));
    const entry = listRecords().find((candidate) => candidate.id === name);
    if (!entry) return send(response, 404, { error: 'no such record' });
    return sendFile(response, join(DEMO_RECORDS, entry.id));
  }
  if (url.pathname.startsWith('/demo/')) {
    const name = url.pathname.slice('/demo/'.length);
    if (name === 'data/game.json') {
      const first = listRecords()[0];
      return sendFile(response, first ? join(DEMO_RECORDS, first.id) : DEMO_RECORD);
    }
    const file = resolve(DEMO, name);
    if (!file.startsWith(DEMO)) return send(response, 403, { error: 'not found' });
    return sendFile(response, file);
  }
  if (url.pathname === '/health') {
    return send(response, 200, { ok: true, players: listPlayers(), embedder: EMBEDDER?.id ?? null, llm: LLM?.id ?? null });
  }
  if (url.pathname === '/v1/players') {
    return send(response, 200, { players: listPlayers() });
  }
  // Which player remembers a session. Answered from the transcript stores on
  // disk, because a brain is only "known" here once something has opened it -
  // the demo asking about a game it has not touched yet would otherwise be told
  // nobody has ever played it.
  if (url.pathname === '/v1/find') {
    const session = url.searchParams.get('session');
    if (!session) return send(response, 400, { error: 'session is required' });
    const turns = Number(url.searchParams.get('turns') ?? NaN);
    const found: Array<{ player: string; turns: number | null }> = [];
    for (const player of listPlayers()) {
      const path = join(ROOT, player, 'transcripts.sqlite');
      if (!existsSync(path)) continue;
      try {
        const transcripts = Transcripts.open(path);
        const match = transcripts.sessions().find((row) => row.id === session);
        transcripts.close();
        if (match) found.push({ player, turns: match.turns ?? null });
      } catch {
        // A store written by an older version is not a reason to fail the lookup.
      }
    }
    const exact = Number.isFinite(turns) ? found.filter((entry) => entry.turns === turns) : found;
    return send(response, 200, { players: (exact.length > 0 ? exact : found).map((entry) => entry.player) });
  }

  // The league: one store at the root, one node per finished game.
  if (url.pathname === '/v1/league' && request.method === 'GET') {
    return send(response, 200, { rows: league().leaderboard() });
  }
  if (url.pathname === '/v1/league/result' && request.method === 'POST') {
    const body = await jsonBody(request);
    const id = stringOr(body.id);
    if (!id) return send(response, 400, { error: 'id is required' });
    const players = Array.isArray(body.players) ? (body.players as Array<Record<string, unknown>>) : [];
    if (players.length === 0) return send(response, 400, { error: 'players is required' });
    const winner = (stringOr(body.winner) as Side | null) ?? null;
    const game: GameResult = {
      id,
      scenario: stringOr(body.scenario) ?? 'unknown',
      seed: numberOr(body.seed) ?? 0,
      turns: numberOr(body.turns) ?? 0,
      winner,
      playedAt: stringOr(body.playedAt) ?? new Date().toISOString(),
      players: players.map((p) => {
        const side = (stringOr(p.side) as Side) ?? 'Allied';
        return {
          player: stringOr(p.player) ?? 'unknown',
          side,
          result: stringOr(p.result) ?? resultFor(side, winner),
          orders: numberOr(p.orders) ?? 0,
          refused: numberOr(p.refused) ?? 0,
          model: stringOr(p.model) ?? undefined,
          mode: stringOr(p.mode) ?? undefined,
          recalls: numberOr(p.recalls) ?? 0,
          blocks: numberOr(p.blocks) ?? 0,
          learned: numberOr(p.learned) ?? 0,
        };
      }),
    };
    league().record(game);
    return send(response, 200, { ok: true, id: game.id });
  }

  // /v1/:player/<action>
  if (parts[0] === 'v1' && parts.length >= 3) {
    const player = decodeURIComponent(parts[1]);
    const action = parts[2];
    const brain = brainFor(player);

    switch (`${request.method} ${action}`) {
      case 'POST session': {
        const body = await jsonBody(request);
        const session = brain.startSession({
          id: stringOr(body.id),
          scenario: stringOr(body.scenario),
          seed: numberOr(body.seed),
        });
        return send(response, 200, { session });
      }
      case 'POST events': {
        const body = await jsonBody(request);
        const session = stringOr(body.session);
        if (!session) return send(response, 400, { error: 'session is required' });
        const events = Array.isArray(body.events) ? body.events : [];
        const written = brain.appendEvents(session, events as never);
        return send(response, 200, { written });
      }
      case 'POST episode': {
        const body = await jsonBody(request);
        const session = stringOr(body.session);
        const text = stringOr(body.text);
        if (!session || !text) return send(response, 400, { error: 'session and text are required' });
        const episode = await brain.writeEpisodeEmbedded({
          sessionId: session,
          id: stringOr(body.id),
          kind: stringOr(body.kind),
          at: stringOr(body.at),
          seq: numberOr(body.seq),
          // The turn is an identifier, not decoration: recall answers "what
          // happened in week 19" by matching it, and an episode that arrives
          // without one can only ever be found by similarity.
          turn: numberOr(body.turn),
          text,
          entities: Array.isArray(body.entities) ? (body.entities as string[]) : [],
        });
        return send(response, 200, episode);
      }
      case 'POST recall': {
        const body = await jsonBody(request);
        const recall = await brain.recall({
          query: stringOr(body.query),
          entities: Array.isArray(body.entities) ? (body.entities as string[]) : [],
          session: stringOr(body.session),
          limit: numberOr(body.limit),
          mode: (stringOr(body.mode) as 'both' | 'transcript' | 'graph' | undefined) ?? 'both',
        });
        return send(response, 200, recall);
      }
      case 'POST note': {
        const body = await jsonBody(request);
        const session = stringOr(body.session);
        const text = stringOr(body.text);
        if (!session || !text) return send(response, 400, { error: 'session and text are required' });
        const note = await brain.note({
          sessionId: session,
          text,
          entities: Array.isArray(body.entities) ? (body.entities as string[]) : [],
          slot: stringOr(body.slot),
        });
        return send(response, 200, note);
      }
      case 'POST reflect': {
        const body = await jsonBody(request);
        const session = stringOr(body.session);
        if (!session) return send(response, 400, { error: 'session is required' });
        const reflection = await brain.reflect({
          sessionId: session,
          outcome: stringOr(body.outcome),
          maxChars: numberOr(body.maxChars),
        });
        return send(response, 200, reflection);
      }
      case 'POST end': {
        const body = await jsonBody(request);
        const session = stringOr(body.session);
        if (!session) return send(response, 400, { error: 'session is required' });
        brain.endSession(session, { outcome: stringOr(body.outcome), turns: numberOr(body.turns) });
        return send(response, 200, { ok: true });
      }
      case 'POST search': {
        const body = await jsonBody(request);
        const query = stringOr(body.query) ?? '';
        const limit = numberOr(body.limit) ?? 8;
        const hits = brain.transcripts.search(query, { limit });
        return send(response, 200, {
          hits,
          text: hits.length === 0 ? 'No matches.' : hits.map((hit) => `${hit.session}#${hit.seq} [${hit.kind}] ${hit.snippet}`).join('\n'),
        });
      }
      case 'GET graph': {
        const focus = url.searchParams.get('focus') === 'all' ? 'all' : 'knowledge';
        return send(response, 200, brain.graph(Number(url.searchParams.get('limit') ?? 250), focus));
      }
      case 'GET stats': {
        return send(response, 200, { ...brain.stats(), llmUsage: LLM?.usage() ?? null });
      }
      case 'GET read': {
        const session = url.searchParams.get('session') ?? '';
        const from = Number(url.searchParams.get('from') ?? 0);
        const to = Number(url.searchParams.get('to') ?? Number.MAX_SAFE_INTEGER);
        return send(response, 200, brain.transcripts.read(session, from, Math.min(to, 10_000)));
      }
      case 'GET sessions': {
        return send(response, 200, { sessions: brain.transcripts.sessions() });
      }
      case 'GET node': {
        const id = url.searchParams.get('id') ?? '';
        const node = brain.sourceEvents(id);
        return node ? send(response, 200, node) : send(response, 404, { error: 'no such node' });
      }
      default:
        return send(response, 404, { error: `no route for ${request.method} /v1/${player}/${action}` });
    }
  }

  send(response, 404, { error: 'not found' });
}

// ---- plumbing ---------------------------------------------------------

async function jsonBody(request: IncomingMessage): Promise<Record<string, unknown>> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  if (chunks.length === 0) return {};
  try {
    const parsed = JSON.parse(Buffer.concat(chunks).toString('utf8')) as unknown;
    return typeof parsed === 'object' && parsed !== null ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

function send(response: ServerResponse, status: number, body: unknown): void {
  const payload = JSON.stringify(body);
  response.writeHead(status, { 'content-type': 'application/json', 'content-length': Buffer.byteLength(payload) });
  response.end(payload);
}

const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

/** Static files, both for the demo and for the inspector's images. */
function sendFile(response: ServerResponse, path: string): void {
  if (!existsSync(path)) return send(response, 404, { error: `no such file: ${path}` });
  try {
    const body = readFileSync(path);
    response.writeHead(200, {
      'content-type': MIME[extname(path)] ?? 'application/octet-stream',
      'content-length': body.length,
      'cache-control': 'no-cache',
    });
    response.end(body);
  } catch (error) {
    send(response, 500, { error: error instanceof Error ? error.message : String(error) });
  }
}

function sendHtml(response: ServerResponse, status: number, html: string): void {
  response.writeHead(status, { 'content-type': 'text/html; charset=utf-8' });
  response.end(html);
}

function stringOr(value: unknown): string | undefined {
  return typeof value === 'string' && value.length > 0 ? value : undefined;
}

function numberOr(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

if (import.meta.main) {
  const PORT = Number(required('MEMORY_PORT'));
  createMemoryServer().listen(PORT, HOST, () => {
    console.log(`memory listening on http://${HOST}:${PORT} (root ${ROOT}, embedder ${EMBEDDER?.id ?? 'none'}, llm ${LLM?.id ?? 'none'})`);
  });
}
