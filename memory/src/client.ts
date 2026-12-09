/**
 * A brain over HTTP, for when a daemon owns the store.
 *
 * A Relate store takes one writer, so the CLI cannot open a brain that `engram
 * serve` is holding. Setting ENGRAM_URL makes the CLI a client of the daemon
 * instead — the same brain the harness and any MCP agent are talking to.
 */

import { Brain, type GraphEdge, type GraphNode, type Pointer, type Recall } from './brain.ts';
import type { EventRow, FoundEvent, SessionRow } from './transcripts.ts';

export interface Engram {
  recall(input: {
    query?: string;
    entities?: string[];
    session?: string;
    limit?: number;
    mode?: 'both' | 'transcript' | 'graph';
  }): Promise<Recall>;
  note(input: { sessionId: string; text: string; entities?: string[]; slot?: string }): Promise<{
    id: string;
    episodeId?: string;
    superseded?: string;
  }>;
  reflect(input: { sessionId: string; outcome?: string; maxChars?: number }): Promise<{
    reusable: boolean;
    why?: string;
    written: { procedures: number; doctrines: number; facts: number };
    episode?: string;
  }>;
  writeEpisode(input: {
    sessionId: string;
    kind?: string;
    at?: string;
    seq?: number;
    text: string;
    entities?: string[];
  }): Promise<{ id: string }>;
  search(query: string, options?: { limit?: number; session?: string }): Promise<FoundEvent[]>;
  read(session: string, from: number, to: number): Promise<EventRow[]>;
  sessions(): Promise<SessionRow[]>;
  graph(limit?: number): Promise<{ nodes: GraphNode[]; edges: GraphEdge[] }>;
  stats(): Promise<Record<string, unknown>>;
  close(): void;
}

export class EngramHttp implements Engram {
  readonly #base: string;
  readonly #player: string;

  constructor(base: string, player: string) {
    this.#base = base.replace(/\/$/, '');
    this.#player = player;
  }

  async #post<T>(action: string, body: Record<string, unknown>): Promise<T> {
    const response = await fetch(`${this.#base}/v1/${encodeURIComponent(this.#player)}/${action}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    });
    if (!response.ok) throw new Error(`${action}: ${response.status} ${await response.text()}`);
    return (await response.json()) as T;
  }

  async #get<T>(action: string, query: Record<string, string | number> = {}): Promise<T> {
    const params = new URLSearchParams(Object.entries(query).map(([key, value]) => [key, String(value)]));
    const response = await fetch(`${this.#base}/v1/${encodeURIComponent(this.#player)}/${action}?${params}`);
    if (!response.ok) throw new Error(`${action}: ${response.status} ${await response.text()}`);
    return (await response.json()) as T;
  }

  recall(input: {
    query?: string;
    entities?: string[];
    session?: string;
    limit?: number;
    mode?: 'both' | 'transcript' | 'graph';
  }): Promise<Recall> {
    return this.#post<Recall>('recall', input as Record<string, unknown>);
  }

  note(input: { sessionId: string; text: string; entities?: string[]; slot?: string }) {
    return this.#post<{ id: string; episodeId?: string; superseded?: string }>('note', {
      session: input.sessionId,
      text: input.text,
      entities: input.entities ?? [],
      slot: input.slot,
    });
  }

  reflect(input: { sessionId: string; outcome?: string; maxChars?: number }) {
    return this.#post<{
      reusable: boolean;
      why?: string;
      written: { procedures: number; doctrines: number; facts: number };
      episode?: string;
    }>('reflect', { session: input.sessionId, outcome: input.outcome, maxChars: input.maxChars });
  }

  writeEpisode(input: {
    sessionId: string;
    kind?: string;
    at?: string;
    seq?: number;
    text: string;
    entities?: string[];
  }): Promise<{ id: string }> {
    return this.#post<{ id: string }>('episode', input as unknown as Record<string, unknown>);
  }

  async search(query: string, options: { limit?: number; session?: string } = {}): Promise<FoundEvent[]> {
    const body = await this.#post<{ hits: FoundEvent[] }>('search', { query, limit: options.limit, session: options.session });
    return body.hits ?? [];
  }

  read(session: string, from: number, to: number): Promise<EventRow[]> {
    return this.#get<EventRow[]>('read', { session, from, to });
  }

  async sessions(): Promise<SessionRow[]> {
    const body = await this.#get<{ sessions: SessionRow[] }>('sessions');
    return body.sessions ?? [];
  }

  graph(limit = 200): Promise<{ nodes: GraphNode[]; edges: GraphEdge[] }> {
    return this.#get<{ nodes: GraphNode[]; edges: GraphEdge[] }>('graph', { limit });
  }

  stats(): Promise<Record<string, unknown>> {
    return this.#get<Record<string, unknown>>('stats');
  }

  close(): void {
    // The daemon owns the store; a client has nothing to close.
  }
}

/** A brain in this process, wearing the same interface as the remote one. */
export class EngramLocal implements Engram {
  readonly #brain: Brain;

  constructor(brain: Brain) {
    this.#brain = brain;
  }

  recall(input: {
    query?: string;
    entities?: string[];
    session?: string;
    limit?: number;
    mode?: 'both' | 'transcript' | 'graph';
  }): Promise<Recall> {
    return this.#brain.recall(input);
  }

  note(input: { sessionId: string; text: string; entities?: string[]; slot?: string }) {
    return this.#brain.note(input);
  }

  reflect(input: { sessionId: string; outcome?: string; maxChars?: number }) {
    return this.#brain.reflect(input);
  }

  async writeEpisode(input: {
    sessionId: string;
    kind?: string;
    at?: string;
    seq?: number;
    text: string;
    entities?: string[];
  }): Promise<{ id: string }> {
    return this.#brain.writeEpisode(input);
  }

  async search(query: string, options: { limit?: number; session?: string } = {}): Promise<FoundEvent[]> {
    return this.#brain.transcripts.search(query, options);
  }

  async read(session: string, from: number, to: number): Promise<EventRow[]> {
    return this.#brain.transcripts.read(session, from, to);
  }

  async sessions(): Promise<SessionRow[]> {
    return this.#brain.transcripts.sessions();
  }

  async graph(limit = 200) {
    return this.#brain.graph(limit);
  }

  async stats(): Promise<Record<string, unknown>> {
    return this.#brain.stats() as unknown as Record<string, unknown>;
  }

  close(): void {
    this.#brain.close();
  }
}

export type { Pointer, Recall };
