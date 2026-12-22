/**
 * Loads the repository's .env. Import this before anything that reads
 * `process.env`. A variable that is already set wins, and tests ignore the file
 * so a developer's settings cannot change their result.
 */

import { existsSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * MEMORY_URL as the caller set it, not as .env did. The CLI becomes a client of
 * that service when it is set, which must be a choice: a script building a store
 * of its own would otherwise write to the running service.
 */
export const callerMemoryUrl = process.env.MEMORY_URL;

const file = resolve(import.meta.dirname, '../../.env');
if (!process.env.NODE_TEST_CONTEXT && existsSync(file)) process.loadEnvFile(file);

export function required(name: string): string {
  const value = process.env[name];
  if (value) return value;
  console.error(`${name} is not set; add it to .env (see .env.example)`);
  process.exit(2);
}
