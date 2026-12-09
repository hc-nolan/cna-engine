/**
 * Credentials without putting them on a command line: `ps` shows arguments, and
 * an env var is inherited by every child. So a key may be named by reference —
 * the file is read at startup and the value never leaves this process.
 *
 *   ENGRAM_LLM_KEY=sk-…                       (fine for a throwaway container)
 *   ENGRAM_LLM_KEY_JSON=~/.pi/agent/auth.json#opencode-go.key
 *   ENGRAM_LLM_KEY_FILE=~/.config/engram/key   (whole file is the secret)
 */

import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

export function secret(envName: string): string | undefined {
  const direct = process.env[envName];
  if (direct && direct.length > 0) return direct;

  const reference = process.env[`${envName}_JSON`];
  if (reference) return readJsonPath(reference);

  const file = process.env[`${envName}_FILE`];
  if (file) return readFileSync(expand(file), 'utf8').trim();

  return undefined;
}

function readJsonPath(reference: string): string | undefined {
  const hash = reference.lastIndexOf('#');
  const file = hash === -1 ? reference : reference.slice(0, hash);
  const path = hash === -1 ? '' : reference.slice(hash + 1);
  const document = JSON.parse(readFileSync(expand(file), 'utf8')) as unknown;
  let cursor: unknown = document;
  for (const step of path.split('.').filter(Boolean)) {
    if (typeof cursor !== 'object' || cursor === null) return undefined;
    cursor = (cursor as Record<string, unknown>)[step];
  }
  return typeof cursor === 'string' ? cursor : undefined;
}

function expand(path: string): string {
  if (path === '~') return homedir();
  if (path.startsWith('~/')) return join(homedir(), path.slice(2));
  return path;
}
