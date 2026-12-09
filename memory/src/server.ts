/**
 * Engram over HTTP, so a harness in any language can use it. The Rust CNA
 * harness is one such client; a coding agent's shell is another.
 *
 * Binds to 127.0.0.1 by default: this serves one person's memory, not the world.
 * Set ENGRAM_HOST=0.0.0.0 deliberately when a container needs it.
 */

import { randomUUID } from 'node:crypto';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { resolve } from 'node:path';
import { Brain } from './brain.ts';
import { secret } from './config.ts';
import { hashingEmbedder, localEmbedder, openAiEmbedder, type Embedder } from './embed.ts';
import { inspectorHtml } from './inspector.ts';
import { openAiLlm, type Llm } from './llm.ts';

const ROOT = process.env.ENGRAM_ROOT ?? resolve('players');
const PORT = Number(process.env.ENGRAM_PORT ?? 4319);
const HOST = process.env.ENGRAM_HOST ?? '127.0.0.1';

/** One brain per player, opened on first use. */
const brains = new Map<string, Brain>();

export async function embedderFromEnv(): Promise<Embedder | undefined> {
  const kind = (process.env.ENGRAM_EMBED ?? 'none').toLowerCase();
  if (kind === 'none' || kind === 'off') return undefined;
  if (kind === 'hash') return hashingEmbedder(Number(process.env.ENGRAM_EMBED_DIM ?? 256));
  if (kind === 'local') {
    try {
      return await localEmbedder({ model: process.env.ENGRAM_EMBED_MODEL });
    } catch (error) {
      console.warn(`engram: local embedder unavailable (${error instanceof Error ? error.message : error}); falling back to hashing`);
      return hashingEmbedder(Number(process.env.ENGRAM_EMBED_DIM ?? 256));
    }
  }
  if (kind === 'openai') {
    const baseUrl = process.env.ENGRAM_EMBED_URL;
    const model = process.env.ENGRAM_EMBED_MODEL;
    if (!baseUrl || !model) throw new Error('ENGRAM_EMBED=openai needs ENGRAM_EMBED_URL and ENGRAM_EMBED_MODEL');
    return openAiEmbedder({
      baseUrl,
      model,
      dim: Number(process.env.ENGRAM_EMBED_DIM ?? 1024),
      apiKey: secret('ENGRAM_EMBED_KEY'),
    });
  }
  throw new Error(`unknown ENGRAM_EMBED ${kind} (use none|hash|openai)`);
}

export function llmFromEnv(): Llm | undefined {
  const baseUrl = process.env.ENGRAM_LLM_URL;
  const model = process.env.ENGRAM_LLM_MODEL;
  if (!baseUrl || !model) return undefined;
  const headers: Record<string, string> = { ...parseHeaders(process.env.ENGRAM_LLM_HEADERS) };
  // OpenCode's gateway refuses a request it cannot route to a session, and it is
  // the cheapest way to reach the model this project was developed against.
  if (baseUrl.includes('opencode.ai') && !Object.keys(headers).some((name) => name.toLowerCase() === 'x-opencode-session')) {
    headers['x-opencode-session'] = `engram-${randomUUID()}`;
  }
  return openAiLlm({
    baseUrl,
    model,
    apiKey: secret('ENGRAM_LLM_KEY'),
    temperature: Number(process.env.ENGRAM_LLM_TEMPERATURE ?? 0),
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

const LOG_REQUESTS = process.env.ENGRAM_LOG_REQUESTS === '1';

export function createEngramServer() {
  return createServer(async (request, response) => {
    const started = Date.now();
    if (LOG_REQUESTS) {
      // A run's value is easier to argue with a log of what the brain was asked.
      response.on('finish', () => {
        console.error(`engram ${request.method} ${request.url} ${response.statusCode} ${Date.now() - started}ms`);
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
    const players = [...brains.keys()];
    return sendHtml(response, 200, inspectorHtml(players.length > 0 ? players : ['axis-01']));
  }
  if (url.pathname === '/health') {
    return send(response, 200, { ok: true, players: [...brains.keys()], embedder: EMBEDDER?.id ?? null, llm: LLM?.id ?? null });
  }
  if (url.pathname === '/v1/players') {
    return send(response, 200, { players: [...brains.keys()] });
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
        const episode = brain.writeEpisode({
          sessionId: session,
          id: stringOr(body.id),
          kind: stringOr(body.kind),
          at: stringOr(body.at),
          seq: numberOr(body.seq),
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
        return send(response, 200, brain.graph(Number(url.searchParams.get('limit') ?? 400)));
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
  createEngramServer().listen(PORT, HOST, () => {
    console.log(`engram listening on http://${HOST}:${PORT} (root ${ROOT}, embedder ${EMBEDDER?.id ?? 'none'}, llm ${LLM?.id ?? 'none'})`);
  });
}
