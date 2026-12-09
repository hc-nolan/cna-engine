import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

/**
 * The MCP server is the way most agents will meet Engram, so it is tested the way
 * they meet it: a child process, newline-delimited JSON-RPC over stdio, and
 * nothing but protocol on stdout.
 */

const here = dirname(fileURLToPath(import.meta.url));
const root = mkdtempSync(join(tmpdir(), 'engram-mcp-'));

function run(messages: unknown[], env: Record<string, string> = {}): Promise<string[]> {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [join(here, '..', 'src', 'mcp.ts')], {
      env: {
        ...process.env,
        ENGRAM_ROOT: root,
        ENGRAM_PLAYER: 'test-player',
        // Nothing is listening here, so the server opens the store itself instead
        // of deferring to a daemon that happens to be running on the dev machine.
        ENGRAM_URL: 'http://127.0.0.1:9',
        ...env,
      },
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    const lines: string[] = [];
    let buffer = '';
    child.stdout.on('data', (chunk: Buffer) => {
      buffer += chunk.toString('utf8');
      const parts = buffer.split('\n');
      buffer = parts.pop() ?? '';
      lines.push(...parts.filter(Boolean));
    });
    child.stderr.on('data', () => {});
    child.on('error', reject);
    child.on('close', () => resolve(lines));
    for (const message of messages) child.stdin.write(`${JSON.stringify(message)}\n`);
    child.stdin.end();
  });
}

const call = (id: number, name: string, args: Record<string, unknown>) => ({
  jsonrpc: '2.0',
  id,
  method: 'tools/call',
  params: { name, arguments: args },
});

test('an MCP client can initialise, list tools and keep a note', async () => {
  const lines = await run([
    { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } },
    { jsonrpc: '2.0', method: 'notifications/initialized' },
    { jsonrpc: '2.0', id: 2, method: 'tools/list' },
    call(3, 'engram_note', {
      session: 'mcp-1',
      text: 'Fuel evaporates at nine percent a week; carry a ten percent margin.',
      entities: ['unit/5th-light'],
      slot: 'fuel-evaporation-rate',
    }),
    call(4, 'engram_recall', { query: 'how much petrol will the desert steal', entities: ['unit/5th-light'] }),
    call(5, 'engram_stats', {}),
  ]);

  const byId = new Map<number, Record<string, unknown>>();
  for (const line of lines) {
    const message = JSON.parse(line) as { id?: number };
    if (typeof message.id === 'number') byId.set(message.id, message as Record<string, unknown>);
  }

  const init = byId.get(1) as { result: { serverInfo: { name: string }; capabilities: { tools: object } } };
  assert.equal(init.result.serverInfo.name, 'engram');
  assert.ok(init.result.capabilities.tools);

  const list = byId.get(2) as { result: { tools: { name: string }[] } };
  const names = list.result.tools.map((tool) => tool.name);
  for (const name of ['engram_recall', 'engram_note', 'engram_reflect', 'engram_search', 'engram_stats']) {
    assert.ok(names.includes(name), `missing tool ${name}`);
  }

  const noted = byId.get(3) as { result: { content: { text: string }[] } };
  assert.match(noted.result.content[0].text, /fact\//);

  const recalled = byId.get(4) as { result: { content: { text: string }[] } };
  assert.match(recalled.result.content[0].text, /\[MEMORY\]/, 'recall should return a briefing, not an error');
  assert.match(recalled.result.content[0].text, /evaporat/i);

  const stats = byId.get(5) as { result: { content: { text: string }[] } };
  const parsed = JSON.parse(stats.result.content[0].text) as { facts: number };
  assert.equal(parsed.facts, 1);
});

test('an unknown tool is an error, not a silent success', async () => {
  const lines = await run([call(1, 'engram_nonsense', {})]);
  const message = JSON.parse(lines[0]) as { error?: { code: number } };
  assert.ok(message.error, 'expected a JSON-RPC error');
  assert.equal(message.error?.code, -32603);
});
