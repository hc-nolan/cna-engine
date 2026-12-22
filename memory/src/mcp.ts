#!/usr/bin/env node
/**
 * Memory as an MCP server, so any agent (Claude Code, pi, an editor) gets a
 * memory instead of a blank prompt. One process, one brain, one player.
 *
 *   { "mcpServers": { "memory": { "command": "node",
 *       "args": ["/path/to/memory/src/mcp.ts"],
 *       "env": { "MEMORY_PLAYER": "hayden", "MEMORY_ROOT": "/path/to/players" } } } }
 *
 * Transport is stdio with newline-delimited JSON-RPC 2.0. Nothing but protocol
 * messages may go to stdout; diagnostics go to stderr.
 */

import './env.ts';
import { createInterface } from 'node:readline';
import { resolve } from 'node:path';
import { Brain } from './brain.ts';
import { brainFor } from './server.ts';

const PLAYER = process.env.MEMORY_PLAYER ?? 'default';
const ROOT = process.env.MEMORY_ROOT ?? resolve(import.meta.dirname, '../../players');

/**
 * A Relate store takes an exclusive lock, so exactly one process may own a
 * player's brain. If the daemon is up we talk to it; otherwise we open the store
 * ourselves and become the owner. Clients never have to care which.
 */
const REMOTE = await findDaemon();

async function findDaemon(): Promise<string | undefined> {
  const candidate = process.env.MEMORY_URL;
  if (!candidate) return undefined;
  try {
    const response = await fetch(`${candidate}/health`, { signal: AbortSignal.timeout(400) });
    return response.ok ? candidate : undefined;
  } catch {
    return undefined;
  }
}

async function remote(name: string, args: Args): Promise<string> {
  const target = typeof args.session === 'string' ? args.session : session;
  const post = async (action: string, body: Args) => {
    const response = await fetch(`${REMOTE}/v1/${encodeURIComponent(PLAYER)}/${action}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    });
    if (!response.ok) throw new Error(`${action}: ${response.status} ${await response.text()}`);
    return (await response.json()) as Record<string, unknown>;
  };
  switch (name) {
    case 'memory_recall': {
      const recall = await post('recall', {
        query: args.query,
        entities: args.entities ?? [],
        session: target,
        limit: args.limit,
        mode: args.mode ?? 'both',
      });
      return String(recall.block || 'Nothing recalled for that. This is new ground.');
    }
    case 'memory_note':
      return JSON.stringify(await post('note', { session: target ?? 'adhoc', text: args.text, entities: args.entities ?? [], slot: args.slot }));
    case 'memory_reflect':
      return JSON.stringify(await post('reflect', { session: target ?? 'adhoc', outcome: args.outcome }));
    case 'memory_search': {
      const hits = await post('search', { query: args.query, limit: args.limit });
      return String(hits.text ?? '');
    }
    case 'memory_stats': {
      const response = await fetch(`${REMOTE}/v1/${encodeURIComponent(PLAYER)}/stats`);
      return JSON.stringify(await response.json());
    }
    default:
      throw new Error(`unknown tool ${name}`);
  }
}

/** The brain the tools act on: one player, one session at a time. */
function brain(): Brain {
  process.env.MEMORY_ROOT ??= ROOT;
  return brainFor(PLAYER);
}

let session: string | undefined = process.env.MEMORY_SESSION;

const TOOLS = [
  {
    name: 'memory_recall',
    description:
      'Recall what this player already knows that bears on the current situation. Returns a short briefing with citations; call it before planning, not after.',
    inputSchema: {
      type: 'object',
      properties: {
        query: { type: 'string', description: 'The situation in a sentence.' },
        entities: { type: 'array', items: { type: 'string' }, description: 'Entity keys such as unit/5th-light or hex/q,r.' },
        session: { type: 'string', description: 'Session to search within. Defaults to the one this process knows.' },
        limit: { type: 'number', description: 'Pointers to return, default 6.' },
        mode: { type: 'string', enum: ['both', 'transcript', 'graph'], description: 'Which half of the brain to use.' },
      },
    },
  },
  {
    name: 'memory_note',
    description:
      'Keep one durable claim, linked to the entities it is about. Give a slot when the claim replaces an earlier one (a rate, a rule of thumb, a preference) so the old one is closed rather than lost.',
    inputSchema: {
      type: 'object',
      properties: {
        text: { type: 'string', description: 'The claim, in one or two sentences.' },
        entities: { type: 'array', items: { type: 'string' } },
        slot: { type: 'string', description: 'Stable name for the claim, e.g. fuel-evaporation-rate.' },
        session: { type: 'string' },
      },
      required: ['text'],
    },
  },
  {
    name: 'memory_reflect',
    description:
      'Ask whether anything reusable came out of a session. Gated: it writes nothing unless the session actually taught something. Run it when a session ends, not every turn.',
    inputSchema: {
      type: 'object',
      properties: {
        session: { type: 'string' },
        outcome: { type: 'string', description: 'How it ended, in a line.' },
      },
    },
  },
  {
    name: 'memory_search',
    description: 'Full-text search the verbatim transcript log, with citations as session#seq.',
    inputSchema: {
      type: 'object',
      properties: { query: { type: 'string' }, limit: { type: 'number' } },
      required: ['query'],
    },
  },
  {
    name: 'memory_stats',
    description: 'How much this brain holds: nodes, facts, procedures, sessions, events.',
    inputSchema: { type: 'object', properties: {} },
  },
] as const;

type Args = Record<string, unknown>;

async function call(name: string, args: Args): Promise<{ content: { type: 'text'; text: string }[] }> {
  if (REMOTE) return text(await remote(name, args));
  const active = brain();
  const target = typeof args.session === 'string' ? args.session : session;

  switch (name) {
    case 'memory_recall': {
      const recall = await active.recall({
        query: typeof args.query === 'string' ? args.query : undefined,
        entities: Array.isArray(args.entities) ? (args.entities as string[]) : [],
        session: target,
        limit: typeof args.limit === 'number' ? args.limit : undefined,
        mode: (args.mode as 'both' | 'transcript' | 'graph' | undefined) ?? 'both',
      });
      return text(recall.block || 'Nothing recalled for that. This is new ground.');
    }
    case 'memory_note': {
      const written = await active.note({
        sessionId: target ?? 'adhoc',
        text: String(args.text ?? ''),
        entities: Array.isArray(args.entities) ? (args.entities as string[]) : [],
        slot: typeof args.slot === 'string' ? args.slot : undefined,
      });
      return text(JSON.stringify(written));
    }
    case 'memory_reflect': {
      const reflection = await active.reflect({
        sessionId: target ?? 'adhoc',
        outcome: typeof args.outcome === 'string' ? args.outcome : undefined,
      });
      return text(JSON.stringify(reflection));
    }
    case 'memory_search': {
      const hits = active.transcripts.search(String(args.query ?? ''), {
        limit: typeof args.limit === 'number' ? args.limit : 8,
      });
      return text(hits.length === 0 ? 'No matches.' : hits.map((hit) => `${hit.session}#${hit.seq} [${hit.kind}] ${hit.snippet}`).join('\n'));
    }
    case 'memory_stats':
      return text(JSON.stringify(active.stats()));
    default:
      throw new Error(`unknown tool ${name}`);
  }
}

function text(body: string): { content: { type: 'text'; text: string }[] } {
  return { content: [{ type: 'text', text: body }] };
}

function reply(id: unknown, result: unknown): void {
  process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id, result })}\n`);
}

function fail(id: unknown, code: number, message: string): void {
  process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id, error: { code, message } })}\n`);
}

async function handle(message: { id?: unknown; method?: string; params?: Args }): Promise<void> {
  const { id, method } = message;
  const params = (message.params ?? {}) as Args;

  switch (method) {
    case 'initialize':
      // A client may name the session; otherwise the tools fall back to MEMORY_SESSION.
      if (typeof params.session === 'string') session = params.session;
      return reply(id, {
        protocolVersion: '2025-06-18',
        capabilities: { tools: {} },
        serverInfo: { name: 'memory', version: '0.1.0' },
        instructions: `Memory is ${PLAYER}'s memory. Call memory_recall before planning and memory_reflect when a session ends.`,
      });
    case 'notifications/initialized':
    case 'notifications/cancelled':
      return;
    case 'ping':
      return reply(id, {});
    case 'tools/list':
      return reply(id, { tools: TOOLS });
    case 'tools/call': {
      const name = String(params.name ?? '');
      const args = (params.arguments ?? {}) as Args;
      try {
        return reply(id, await call(name, args));
      } catch (error) {
        return fail(id, -32603, error instanceof Error ? error.message : String(error));
      }
    }
    default:
      if (id !== undefined) fail(id, -32601, `method not found: ${method}`);
  }
}

if (import.meta.main) {
  const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
  lines.on('line', (line) => {
    const trimmed = line.trim();
    if (!trimmed) return;
    let message: { id?: unknown; method?: string; params?: Args };
    try {
      message = JSON.parse(trimmed) as typeof message;
    } catch {
      process.stderr.write(`memory: ignoring unparseable line\n`);
      return;
    }
    void handle(message).catch((error: unknown) => {
      process.stderr.write(`memory: ${error instanceof Error ? error.message : String(error)}\n`);
    });
  });
  lines.on('close', () => {
    if (REMOTE) return;
    try {
      brain().close();
    } catch {
      // closing a brain twice is not an error worth reporting to a client
    }
  });
}
