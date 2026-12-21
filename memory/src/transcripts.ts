/**
 * L2: the immutable event log. Append-only rows in SQLite with an FTS5 index,
 * plus the verbatim-window read that citations resolve to.
 *
 * This tier is the lossless source of truth. Everything in the graph can be
 * rebuilt from it, and when a pointer in L1 is not enough, the agent reads the
 * events themselves.
 *
 * Uses Node's built-in `node:sqlite` (24+), so the log adds no dependency and
 * nothing to compile.
 */

import { DatabaseSync } from 'node:sqlite';
import { dirname } from 'node:path';
import { mkdirSync } from 'node:fs';

/** One line of history: a turn, a decision, a refusal, a result. */
export interface EventRow {
  seq: number;
  kind: string;
  text: string;
  at?: string | null;
  turn?: number | null;
  side?: string | null;
  role?: string | null;
  /** Opaque pointer back to the harness (decision seq, event index, game id). */
  ref?: string | null;
}

export interface SessionRow {
  id: string;
  scenario?: string | null;
  seed?: number | null;
  startedAt?: string | null;
  endedAt?: string | null;
  outcome?: string | null;
  turns?: number | null;
}

export interface FoundEvent {
  id: number;
  session: string;
  seq: number;
  kind: string;
  turn: number | null;
  side: string | null;
  text: string;
  snippet: string;
  score: number;
}

export class Transcripts {
  readonly path: string;
  #db: DatabaseSync;
  #closed = false;

  private constructor(path: string, db: DatabaseSync) {
    this.path = path;
    this.#db = db;
  }

  static open(path: string): Transcripts {
    mkdirSync(dirname(path), { recursive: true });
    const db = new DatabaseSync(path);
    db.exec('PRAGMA journal_mode = WAL');
    db.exec(`
      CREATE TABLE IF NOT EXISTS sessions (
        id TEXT PRIMARY KEY,
        scenario TEXT,
        seed INTEGER,
        started_at TEXT,
        ended_at TEXT,
        outcome TEXT,
        turns INTEGER
      );
      CREATE TABLE IF NOT EXISTS events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        at TEXT,
        kind TEXT NOT NULL,
        turn INTEGER,
        side TEXT,
        role TEXT,
        text TEXT NOT NULL,
        ref TEXT,
        closed_at TEXT
      );
      CREATE INDEX IF NOT EXISTS events_session_seq ON events(session_id, seq);
      CREATE UNIQUE INDEX IF NOT EXISTS events_session_seq_unique ON events(session_id, seq);
    `);
    // A store created before `closed_at` existed gets the column, not a new file:
    // the log is the thing this system promises never to lose.
    const columns = db.prepare('PRAGMA table_info(events)').all() as { name: string }[];
    if (!columns.some((column) => column.name === 'closed_at')) {
      db.exec('ALTER TABLE events ADD COLUMN closed_at TEXT');
    }

    // External-content FTS5: the index reads `events.text`, so rows are never
    // duplicated and a read window stays the single source of truth.
    db.exec(`
      CREATE VIRTUAL TABLE IF NOT EXISTS events_fts
        USING fts5(text, content='events', content_rowid='id', tokenize='porter unicode61');
      CREATE TRIGGER IF NOT EXISTS events_ai AFTER INSERT ON events BEGIN
        INSERT INTO events_fts(rowid, text) VALUES (new.id, new.text);
      END;
      CREATE TRIGGER IF NOT EXISTS events_ad AFTER DELETE ON events BEGIN
        INSERT INTO events_fts(events_fts, rowid, text) VALUES ('delete', old.id, old.text);
      END;
    `);
    return new Transcripts(path, db);
  }

  openSession(row: SessionRow): void {
    this.#db
      .prepare(
        `INSERT INTO sessions (id, scenario, seed, started_at, ended_at, outcome, turns)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
           scenario = coalesce(excluded.scenario, sessions.scenario),
           seed = coalesce(excluded.seed, sessions.seed),
           started_at = coalesce(excluded.started_at, sessions.started_at),
           ended_at = coalesce(excluded.ended_at, sessions.ended_at),
           outcome = coalesce(excluded.outcome, sessions.outcome),
           turns = coalesce(excluded.turns, sessions.turns)`,
      )
      .run(
        row.id,
        row.scenario ?? null,
        row.seed ?? null,
        row.startedAt ?? null,
        row.endedAt ?? null,
        row.outcome ?? null,
        row.turns ?? null,
      );
  }

  /** Append events. `INSERT OR IGNORE` makes a retried session idempotent. */
  append(sessionId: string, events: EventRow[]): number {
    const insert = this.#db.prepare(
      `INSERT OR IGNORE INTO events (session_id, seq, at, kind, turn, side, role, text, ref)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    );
    let written = 0;
    // A session exists from its first event, whether or not a caller opened it
    // explicitly: `note` from an MCP client must show up in `sessions`.
    this.#db
      .prepare('INSERT OR IGNORE INTO sessions (id, started_at) VALUES (?, ?)')
      .run(sessionId, events[0]?.at ?? new Date().toISOString());

    this.#db.exec('BEGIN');
    try {
      for (const event of events) {
        const result = insert.run(
          sessionId,
          event.seq,
          event.at ?? null,
          event.kind,
          event.turn ?? null,
          event.side ?? null,
          event.role ?? null,
          event.text,
          event.ref ?? null,
        );
        if (Number(result.changes) > 0) written += 1;
      }
      this.#db.exec('COMMIT');
    } catch (error) {
      this.#db.exec('ROLLBACK');
      throw error;
    }
    return written;
  }

  /** Full-text search. Rows come back with a highlighted snippet and a bm25 score. */
  /**
   * Close the log rows behind a fact that has been superseded. The log is
   * immutable — nothing is rewritten or deleted — but "what do I currently
   * believe" must not keep serving the event that taught the old value.
   */
  closeByRef(factId: string, at: string): number {
    const result = this.#db
      .prepare('UPDATE events SET closed_at = ? WHERE ref = ? AND closed_at IS NULL')
      .run(at, factId);
    return Number(result.changes ?? 0);
  }

  search(
    query: string,
    options: { limit?: number; session?: string; anyTerm?: boolean; openOnly?: boolean } = {},
  ): FoundEvent[] {
    const match = toFtsQuery(query, options.anyTerm ? 'or' : 'and');
    if (!match) return [];
    const limit = options.limit ?? 8;
    const rows = this.#db
      .prepare(
        `SELECT e.id AS id, e.session_id AS session, e.seq AS seq, e.kind AS kind,
                e.turn AS turn, e.side AS side, e.text AS text,
                snippet(events_fts, 0, '[', ']', '…', 14) AS snippet,
                bm25(events_fts) AS score
         FROM events_fts
         JOIN events e ON e.id = events_fts.rowid
         WHERE events_fts MATCH ?
           AND (? IS NULL OR e.session_id = ?)
           AND (? = 0 OR e.closed_at IS NULL)
         ORDER BY score
         LIMIT ?`,
      )
      .all(match, options.session ?? null, options.session ?? null, options.openOnly ? 1 : 0, limit);
    return rows as unknown as FoundEvent[];
  }

  /** Verbatim window: what a citation resolves to. */
  read(sessionId: string, fromSeq: number, toSeq: number): EventRow[] {
    const rows = this.#db
      .prepare(
        `SELECT seq, kind, text, at, turn, side, role, ref
         FROM events WHERE session_id = ? AND seq >= ? AND seq <= ? ORDER BY seq`,
      )
      .all(sessionId, fromSeq, toSeq);
    return rows as unknown as EventRow[];
  }

  /** The turns around a hit, for reading a memorable moment in context. */
  context(sessionId: string, seq: number, window = 3): EventRow[] {
    return this.read(sessionId, Math.max(0, seq - window), seq + window);
  }

  sessions(): SessionRow[] {
    return this.#db
      .prepare(
        `SELECT id, scenario, seed, started_at AS startedAt, ended_at AS endedAt, outcome, turns
         FROM sessions ORDER BY coalesce(started_at, '') DESC, id`,
      )
      .all() as unknown as SessionRow[];
  }

  count(): number {
    const row = this.#db.prepare('SELECT count(*) AS n FROM events').get() as { n: number };
    return row.n;
  }

  close(): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#db.close();
  }
}

/**
 * Turn free text into an FTS5 query: every word quoted and ANDed, so the caller
 * cannot inject syntax and so a stray `-` or `*` cannot become an operator.
 */
/**
 * A query the FTS5 parser cannot be talked into doing something else.
 *
 * `and` is what a person means when they search. Recall is different: it gets a
 * sentence about a situation, most of which will not appear in the log, so any
 * term matching is what makes a hit likely at all — bm25 then ranks the rows
 * that match several.
 */
/**
 * Words that carry no search signal. Without this, `anyTerm` recall matched a
 * row for "was": a task like "my move was refused, what should I check" pulled
 * four destroyed garrisons into the briefing and pushed the procedure's caveats
 * out of it.
 */
const STOPWORDS = new Set([
  'a', 'an', 'and', 'are', 'as', 'at', 'be', 'been', 'but', 'by', 'can', 'do', 'does', 'did',
  'for', 'from', 'had', 'has', 'have', 'how', 'i', 'if', 'in', 'is', 'it', 'its', 'me', 'my',
  'not', 'of', 'on', 'or', 'should', 'so', 'that', 'the', 'their', 'them', 'then', 'there',
  'these', 'they', 'this', 'to', 'was', 'we', 'were', 'what', 'when', 'where', 'which', 'who',
  'why', 'will', 'with', 'you', 'your',
]);

export function toFtsQuery(query: string, operator: 'and' | 'or' = 'and'): string {
  const words = [...new Set(
    query
      .toLowerCase()
      .split(/[^\p{L}\p{N}_]+/u)
      // A one-letter word is noise; a one-digit number is a unit id ("unit 7") or
      // a coordinate, which is exactly what a wargame searches for.
      .filter((word) => word.length > 1 || /\d/.test(word))
      // "unit 7" is a real query; "was" is not. Stopwords go only for `anyTerm`,
      // where a single match is enough to put a row in front of the agent.
      .filter((word) => (operator === 'or' ? !STOPWORDS.has(word) : true)),
  )].slice(0, 24);
  if (words.length === 0) return '';
  return words.map((word) => `"${word}"`).join(operator === 'or' ? ' OR ' : ' AND ');
}
