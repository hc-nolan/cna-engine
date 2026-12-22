/**
 * A brain: one player's L0/L1 graph over their own L2 transcripts.
 *
 * Three hooks, and nothing else in the hot path:
 *   `recall` — before a prompt: what do I already know that bears on this?
 *   `note`   — during: this is worth keeping.
 *   `reflect`— after: did anything reusable happen, and what should I write?
 *
 * The brain never decides *for* the agent. It returns pointers with citations
 * into the transcript, so the agent (or a reader) can always resolve a claim to
 * the events it came from.
 */

import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import type { Embedder } from './embed.ts';
import type { Llm } from './llm.ts';
import {
  ENSURE_SESSION,
  LINK_DERIVED,
  RECALL_BY_ENTITY,
  SUPERSEDE,
  WRITE_DOCTRINES,
  WRITE_EPISODE,
  WRITE_FACTS,
  WRITE_PROCEDURES,
} from './schema.ts';
import { Store } from './store.ts';
import { Transcripts, type EventRow } from './transcripts.ts';

export interface BrainOptions {
  /** Directory holding one subdirectory per player. */
  root: string;
  player: string;
  embedder?: Embedder;
  llm?: Llm;
}

export interface Pointer {
  kind: 'procedure' | 'doctrine' | 'fact' | 'transcript' | 'episode';
  text: string;
  /** Which half of the brain produced it: the arm comparison depends on this. */
  via?: 'entity' | 'transcript' | 'vector';
  /** Where this came from: `<session>#<seq>`. Resolves through the transcript store. */
  citation: string;
  score: number;
  id?: string;
  steps?: string[];
  caveats?: string[];
}

export interface Recall {
  pointers: Pointer[];
  /** The block a harness prepends to a prompt. Empty when nothing was found. */
  block: string;
  /** Rough token cost of `block`, so a caller can prove there is no overhead. */
  approxTokens: number;
}

export interface Reflection {
  reusable: boolean;
  why: string;
  written: { procedures: number; doctrines: number; facts: number };
  episode: string;
}

const RRF_K = 60;

/** Episodes are long and numeric; they pool to the middle of the similarity space. */
const EPISODE_FLOOR = 0.6;
/** How much worse than the best episode a sibling may score and still be shown. */
const EPISODE_MARGIN = 0.05;
const MAX_BLOCK_CHARS = 1600;
const DERIVED_WEIGHT = 1.6;

export class Brain {
  readonly player: string;
  readonly store: Store;
  readonly transcripts: Transcripts;
  #embedder?: Embedder;
  #llm?: Llm;

  private constructor(player: string, store: Store, transcripts: Transcripts, embedder?: Embedder, llm?: Llm) {
    this.player = player;
    this.store = store;
    this.transcripts = transcripts;
    this.#embedder = embedder;
    this.#llm = llm;
  }

  static open(options: BrainOptions): Brain {
    const dir = join(options.root, options.player);
    mkdirSync(dir, { recursive: true });
    const store = Store.open(join(dir, 'graph.rl'), { embeddingDim: options.embedder?.dim });
    const transcripts = Transcripts.open(join(dir, 'transcripts.sqlite'));
    const brain = new Brain(options.player, store, transcripts, options.embedder, options.llm);
    // Stores written before derived nodes were linked to their game get the edge
    // on open: a fact with no edges reads as a bug, and it is one.
    brain.linkDerivedToSessions();
    return brain;
  }

  /**
   * Attach every derived node to the session it was learned in. The session id is
   * the second path segment of the node id (`proc/<session>/<seq>/<slug>`), so this
   * works for stores written before the link existed.
   */
  linkDerivedToSessions(): number {
    const orphans = this.store.all<{ id: string }>(
      `MATCH (x) WHERE (x:Fact OR x:Procedure OR x:Doctrine)
         AND NOT EXISTS { MATCH (x)-[:IN_SESSION]->() }
       RETURN x.id AS id`,
    );
    const links = orphans
      .map((row) => ({ id: row.id, session: String(row.id).split('/')[1] ?? '' }))
      .filter((link) => link.session.length > 0);
    if (links.length === 0) return 0;
    this.store.write(LINK_DERIVED, { links });
    return links.length;
  }

  // ---- sessions ---------------------------------------------------------

  startSession(input: { id?: string; scenario?: string; seed?: number; at?: string }): string {
    const at = input.at ?? new Date().toISOString();
    const id = input.id ?? `${slug(input.scenario ?? 'session')}-${at.replace(/[:.]/g, '').slice(0, 15)}`;
    this.transcripts.openSession({ id, scenario: input.scenario, seed: input.seed, startedAt: at });
    this.store.write(
      `MERGE (p:Player {id: $player})
         ON CREATE SET p.name = $player
       WITH p
       MERGE (s:Session {id: $id})
         ON CREATE SET s.scenario = $scenario, s.seed = $seed, s.startedAt = datetime($at)
       MERGE (p)-[:PLAYED]->(s)`,
      { player: this.player, id, scenario: input.scenario ?? null, seed: input.seed ?? null, at },
    );
    return id;
  }

  endSession(sessionId: string, input: { outcome?: string; turns?: number; at?: string } = {}): void {
    const at = input.at ?? new Date().toISOString();
    this.transcripts.openSession({ id: sessionId, endedAt: at, outcome: input.outcome, turns: input.turns });
    this.store.write(
      `MATCH (s:Session {id: $id})
       SET s.endedAt = datetime($at), s.outcome = coalesce($outcome, s.outcome), s.turns = coalesce($turns, s.turns)`,
      { id: sessionId, at, outcome: input.outcome ?? null, turns: input.turns ?? null },
    );
  }

  /**
   * Append history. Events are the L2 record; every derived node points at an
   * episode, which points at a seq range here.
   */
  appendEvents(sessionId: string, events: EventRow[]): number {
    // A session is created by its first event, not by a caller remembering to say
    // so: `note` from an MCP client must not leave an episode with no session,
    // which is how entity links went missing once.
    this.store.write(ENSURE_SESSION, { id: sessionId, at: new Date().toISOString(), scenario: null });
    return this.transcripts.append(sessionId, events);
  }

  // ---- recall -----------------------------------------------------------

  /**
   * What do I already know about this? Entity-anchored traversal, full-text
   * search over the transcript, and (with an embedder) vector search over
   * derived knowledge, fused by reciprocal rank.
   */
  async recall(input: {
    query?: string;
    entities?: string[];
    session?: string;
    limit?: number;
    /** Which arm to serve: the whole brain, transcripts only, or graph only. */
    mode?: 'both' | 'transcript' | 'graph';
  }): Promise<Recall> {
    const limit = input.limit ?? 6;
    const mode = input.mode ?? 'both';
    const useGraph = mode !== 'transcript';
    const useTranscript = mode !== 'graph';
    const ranked = new Map<string, Pointer>();

    const bump = (pointer: Pointer, rank: number) => {
      const key = `${pointer.kind}:${pointer.id ?? pointer.citation}:${pointer.text.slice(0, 40)}`;
      const previous = ranked.get(key);
      // A procedure or a doctrine is the distilled form of what several log lines
      // only instance; let it outrank the raw rows at equal rank. An episode is
      // context — useful, but not a belief — so it sits between the two.
      const weight = pointer.kind === 'transcript' ? 1 : pointer.kind === 'episode' ? 1.2 : DERIVED_WEIGHT;
      const gain = weight / (RRF_K + rank);
      if (previous) previous.score += gain;
      else ranked.set(key, { ...pointer, score: gain });
    };

    // 1. entities the caller named (or that the situation mentions)
    const entityKeys = this.entityKeys(input.entities ?? []);
    if (useGraph && entityKeys.length > 0) {
      const rows = this.store.all<{
        kind: string;
        text: string;
        id: string;
        steps: string[] | null;
        caveats: string[] | null;
        episode: string | null;
        session: string | null;
        seq: number | null;
      }>(RECALL_BY_ENTITY, { keys: entityKeys, limit: limit * 2 });
      rows.forEach((row, index) => {
        if (!row.text) return;
        bump(
          {
            kind: normalizeKind(row.kind),
            text: row.text,
            citation: cite(row.session, row.seq),
            score: 0,
            via: 'entity',
            id: row.id,
            steps: row.steps ?? undefined,
            caveats: row.caveats ?? undefined,
          },
          index,
        );
      });
    }

    // 2. the turn a question names, if it names one.
    //    "What happened in week 19" turns on a number, and a number is exactly
    //    what an embedding flattens: measured with bge-small, the right week's
    //    digest scores 0.70 against the question and a different week's 0.64, so
    //    the vector top-k lands on an arbitrary week. The episode already stores
    //    `seq`, so recall matches the identifier directly instead of asking
    //    cosine to rediscover it.
    if (useGraph && input.query) {
      const turns = [...input.query.matchAll(/(?:week|game-turn|turn)\s*(\d{1,3})\b/gi)].map((m) => Number(m[1]));
      if (turns.length > 0) {
        const rows = this.store.all<{
          text: string;
          id: string;
          session: string | null;
          seq: number | null;
        }>(
          `MATCH (e:Episode)
           WHERE e.turn IN $turns AND ($session IS NULL OR e.session = $session)
           RETURN e.text AS text, e.id AS id, e.session AS session, e.seq AS seq, e.turn AS turn
           ORDER BY e.turn`,
          { turns, session: input.session ?? null },
        );
        // A named turn is not a guess to be fused with other guesses: the caller
        // said which week it means, so that week goes first and the rest of the
        // block answers around it. Rank 1-RRF_K puts it at the head of the fusion
        // without a special case in the sort.
        rows.forEach((row) => {
          if (!row.text) return;
          bump(
            { kind: 'episode', text: row.text, citation: cite(row.session, row.seq), score: 0, via: 'entity', id: row.id },
            1 - RRF_K,
          );
        });
      }
    }

    // 3. full text over the transcript
    if (useTranscript && input.query && input.query.trim().length > 2) {
      // Recall gets a sentence about a situation, not a search box: match on any
      // term and let bm25 rank the rows that share several.
      const found = this.transcripts.search(input.query, {
        limit: limit * 2,
        session: input.session,
        anyTerm: true,
        openOnly: true,
      });
      found.forEach((row, index) => {
        bump(
          {
            kind: 'transcript',
            text: row.snippet || row.text,
            citation: `${row.session}#${row.seq}`,
            score: 0,
            via: 'transcript',
          },
          index,
        );
      });
    }

    // 4. vectors over derived knowledge, when an embedder is configured
    if (useGraph && this.#embedder && input.query && input.query.trim().length > 2) {
      try {
        const [vector] = await this.#embedder.embed([input.query], 'query');
        const rows = [
          ...this.store.all<VectorRow>(
            `MATCH (f:Fact)
             SEARCH f IN (VECTOR INDEX fact_embedding FOR $vector WHERE f.closedAt IS NULL LIMIT $k) SCORE AS score
             OPTIONAL MATCH (f)-[:FROM]->(ep:Episode)
             RETURN 'Fact' AS kind, f.text AS text, f.id AS id,
                    coalesce(f.steps, []) AS steps, coalesce(f.caveats, []) AS caveats,
                    ep.session AS session, ep.seq AS seq, score`,
            { vector, k: limit * 2 },
          ),
          ...this.store.all<VectorRow>(
            `MATCH (p:Procedure)
             SEARCH p IN (VECTOR INDEX procedure_embedding FOR $vector WHERE p.closedAt IS NULL LIMIT $k) SCORE AS score
             OPTIONAL MATCH (p)-[:FROM]->(ep:Episode)
             RETURN 'Procedure' AS kind, p.title AS text, p.id AS id,
                    coalesce(p.steps, []) AS steps, coalesce(p.caveats, []) AS caveats,
                    ep.session AS session, ep.seq AS seq, score`,
            { vector, k: limit * 2 },
          ),
          // Episodes answer "what happened in week 19", which is a continuity
          // question with no entity in it. They were unreachable by vector, so the
          // distilled tier looked useless next to raw transcripts.
          ...this.vectorEpisodes(vector, limit * 2, input.session),
        ];
        // A neighbour below the embedder's floor is not about the query: without
        // this, every recall returns the three facts that exist, whatever was
        // asked, and the block says nothing while looking confident.
        //
        // Episodes need their own bar. Measured with bge-small: a week's digest
        // scores 0.62-0.70 against the question that belongs to it and 0.49-0.64
        // against a different week - a real signal, but a narrow one, because long
        // dense text pools to the middle. The single 0.76 floor that keeps facts
        // honest therefore discarded every episode ever written, which is why the
        // graph arm looked useless next to raw transcripts.
        const floor = this.#embedder.relevanceFloor;
        const bestEpisode = Math.max(
          EPISODE_FLOOR,
          ...rows.filter((row) => row.kind === 'Episode').map((row) => Number(row.score ?? 0)),
        );
        const episodeBar = Math.max(EPISODE_FLOOR, bestEpisode - EPISODE_MARGIN);
        rows
          .filter((row): row is VectorRow & { text: string } => {
            if (!row.text) return false;
            const score = Number(row.score ?? 0);
            return row.kind === 'Episode' ? score >= episodeBar : score >= floor;
          })
          .forEach((row, index) => {
            bump(
              {
                kind: normalizeKind(row.kind),
                text: row.text,
                citation: row.session ? cite(row.session, row.seq) : (row.id ?? ''),
                score: 0,
                via: 'vector',
                id: row.id,
                steps: row.steps ?? undefined,
                caveats: row.caveats ?? undefined,
              },
              index,
            );
          });
      } catch {
        // Vector recall is an optimisation, never a requirement: a missing index
        // or a broken embedder must not break a recall that FTS can serve.
      }
    }

    const pointers = [...ranked.values()].sort((a, b) => b.score - a.score).slice(0, limit);
    const block = renderBlock(pointers);
    return { pointers, block, approxTokens: Math.ceil(block.length / 4) };
  }

  /**
   * Record what a stretch of play was about, without inventing a claim.
   *
   * This is the layer that makes a graph beat a search box: a turn episode that
   * mentions `unit/18` and `hex/28,140` is what lets recall start from what is in
   * play instead of from word overlap. Derived nodes come later, from `reflect`.
   */
  /**
   * Episode vectors, isolated from the fact/procedure queries: an old store has
   * episodes without embeddings, and one empty index must not take the other two
   * down with it.
   */
  private vectorEpisodes(vector: number[], k: number, session?: string): VectorRow[] {
    try {
      return this.store.all<VectorRow>(
        `MATCH (e:Episode)
         SEARCH e IN (VECTOR INDEX episode_embedding FOR $vector
                      WHERE e.closedAt IS NULL AND ($session IS NULL OR e.session = $session)
                      LIMIT $k) SCORE AS score
         RETURN 'Episode' AS kind, e.text AS text, e.id AS id,
                [] AS steps, [] AS caveats,
                e.session AS session, e.seq AS seq, score`,
        { vector, k, session: session ?? null },
      );
    } catch {
      return [];
    }
  }

  /**
   * Write an episode with its embedding, when an embedder is configured. Episode
   * vectors are what let a question in prose reach the turn it is about; without
   * them recall could only find an episode through a named unit or hex.
   */
  async writeEpisodeEmbedded(input: {
    sessionId: string;
    id?: string;
    kind?: string;
    at?: string;
    seq?: number;
    /** Game-Turn the episode covers, when it covers one: the identifier a
     *  question like "what happened in week 19" actually turns on. */
    turn?: number;
    text: string;
    entities?: string[];
  }): Promise<{ id: string }> {
    let embedding: number[] | undefined;
    if (this.#embedder && input.text.trim().length > 0) {
      try {
        const [vector] = await this.#embedder.embed([input.text.slice(0, 900)]);
        embedding = vector;
      } catch {
        embedding = undefined;
      }
    }
    return this.writeEpisode({ ...input, embedding });
  }

  writeEpisode(input: {
    sessionId: string;
    id?: string;
    kind?: string;
    at?: string;
    seq?: number;
    turn?: number;
    text: string;
    entities?: string[];
    embedding?: number[];
  }): { id: string } {
    const at = input.at ?? new Date().toISOString();
    const id = input.id ?? `${input.sessionId}/${input.kind ?? 'episode'}/${input.seq ?? this.nextSeq(input.sessionId)}`;
    this.store.write(WRITE_EPISODE, {
      dim: this.#embedder?.dim ?? 0,
      episode: {
        id,
        session: input.sessionId,
        kind: input.kind ?? 'episode',
        at,
        text: input.text.slice(0, 900),
        seq: input.seq ?? null,
        turn: input.turn ?? null,
        embedding: input.embedding ?? null,
      },
      mentions: (input.entities ?? []).map((key) => ({
        key: key.trim().toLowerCase(),
        name: key.trim().toLowerCase(),
        kind: 'entity',
      })),
    });
    return { id };
  }

  // ---- note -------------------------------------------------------------

  /**
   * Keep this. Writes an episode plus a fact; when the fact fills a `slot`, the
   * previous occupant is closed and linked rather than overwritten.
   */
  async note(input: {
    sessionId: string;
    text: string;
    entities?: string[];
    slot?: string;
    kind?: string;
    at?: string;
  }): Promise<{ id: string; episodeId: string; superseded?: string }> {
    const at = input.at ?? new Date().toISOString();
    const seq = this.nextSeq(input.sessionId);
    const episodeId = `${input.sessionId}/note/${seq}`;
    // The id identifies this write; the slot is what a successor closes. Reusing
    // the slot as the id made a correction overwrite its predecessor.
    const id = `fact/${input.sessionId}/${seq}`;
    const embedding = this.#embedder ? (await this.#embedder.embed([input.text]))[0] : undefined;

    this.appendEvents(input.sessionId, [
      { seq, kind: input.kind ?? 'note', text: input.text, at, ref: id },
    ]);
    this.store.write(WRITE_EPISODE, {
      dim: this.#embedder?.dim ?? 0,
      episode: { id: episodeId, session: input.sessionId, kind: 'note', at, text: input.text, seq, embedding: null },
      mentions: (input.entities ?? []).map((key) => ({ key, name: key, kind: 'entity' })),
    });
    this.store.write(WRITE_FACTS, {
      episodeId,
      at,
      dim: this.#embedder?.dim ?? null,
      facts: [
        {
          id,
          text: input.text,
          slot: input.slot ?? null,
          validFrom: at,
          about: input.entities ?? [],
          embedding: embedding ?? null,
        },
      ],
    });
    const superseded = this.store.one<{ replaced: string }>(SUPERSEDE, {
      slots: [{ id, slot: input.slot ?? null }],
    })?.replaced;
    if (superseded) this.transcripts.closeByRef(superseded, at);
    return { id, episodeId, superseded };
  }

  // ---- reflect ----------------------------------------------------------

  /**
   * Did anything reusable happen? Gated: a cheap model is asked, and only a yes
   * produces nodes. Procedures are the prize; facts are the cheap tier.
   */
  async reflect(input: { sessionId: string; outcome?: string; at?: string; maxChars?: number }): Promise<Reflection> {
    const at = input.at ?? new Date().toISOString();
    const seq = this.nextSeq(input.sessionId);
    const episodeId = `${input.sessionId}/reflect/${seq}`;

    if (!this.#llm) {
      return { reusable: false, why: 'no model configured', written: { procedures: 0, doctrines: 0, facts: 0 }, episode: episodeId };
    }

    const digest = this.digest(input.sessionId, input.maxChars ?? 8000);
    const extraction = await this.#llm.json<Extraction>(
      EXTRACT_SYSTEM,
      `SESSION: ${input.sessionId}\nOUTCOME: ${input.outcome ?? 'unknown'}\n\nTRANSCRIPT\n${digest}`,
    );

    if (!extraction.reusable) {
      return {
        reusable: false,
        why: extraction.why ?? 'nothing reusable',
        written: { procedures: 0, doctrines: 0, facts: 0 },
        episode: episodeId,
      };
    }

    const procedures = (extraction.procedures ?? []).slice(0, 6);
    const doctrines = (extraction.doctrines ?? []).slice(0, 6);
    const facts = (extraction.facts ?? []).slice(0, 8);
    const texts = [...procedures.map((p) => `${p.title}. ${p.steps.join(' ')}`), ...doctrines.map((d) => d.text), ...facts.map((f) => f.text)];
    const vectors = this.#embedder && texts.length > 0 ? await this.#embedder.embed(texts) : [];

    this.appendEvents(input.sessionId, [
      { seq, kind: 'reflection', text: `reflected: ${extraction.why ?? ''}`, at, ref: episodeId },
    ]);
    this.store.write(WRITE_EPISODE, {
      dim: this.#embedder?.dim ?? 0,
      episode: { id: episodeId, session: input.sessionId, kind: 'reflection', at, text: extraction.why ?? '', seq, embedding: null },
      mentions: this.entityKeys([...procedures, ...doctrines, ...facts].flatMap((x) => x.about ?? [])).map((key) => ({
        key,
        name: key,
        kind: 'entity',
      })),
    });

    let offset = 0;
    this.store.write(WRITE_PROCEDURES, {
      episodeId,
      at,
      dim: this.#embedder?.dim ?? null,
      procedures: procedures.map((p) => ({
        id: `proc/${input.sessionId}/${seq}/${slug(p.title).slice(0, 24)}`,
        title: p.title,
        steps: p.steps,
        caveats: p.caveats ?? [],
        about: p.about ?? [],
        embedding: vectors[offset++] ?? null,
      })),
    });
    this.store.write(WRITE_DOCTRINES, {
      episodeId,
      at,
      doctrines: doctrines.map((d) => ({ id: `doc/${input.sessionId}/${seq}/${slug(d.text).slice(0, 24)}`, text: d.text })),
    });
    this.store.write(WRITE_FACTS, {
      episodeId,
      at,
      dim: this.#embedder?.dim ?? null,
      facts: facts.map((f) => ({
        id: `fact/${input.sessionId}/${seq}/${slug(f.text).slice(0, 24)}`,
        text: f.text,
        slot: f.slot ?? null,
        validFrom: f.validFrom ?? at,
        about: f.about ?? [],
        embedding: vectors[offset++] ?? null,
      })),
    });
    // Every derived node names its game, so a learning read on its own still says
    // where it came from - and so a fact is never a node with no edges.
    this.linkDerivedToSessions();
    for (const fact of facts) {
      if (fact.slot) {
        this.store.write(SUPERSEDE, { slots: [{ id: `fact/${input.sessionId}/${seq}/${slug(fact.text).slice(0, 24)}`, slot: fact.slot }] });
      }
    }

    return {
      reusable: true,
      why: extraction.why ?? '',
      written: { procedures: procedures.length, doctrines: doctrines.length, facts: facts.length },
      episode: episodeId,
    };
  }

  // ---- reading ----------------------------------------------------------

  /**
   * Nodes and edges for the inspector.
   *
   * Two views, because a campaign store is 900 episodes and 4 facts, and drawing
   * all of it shows a transcript with a few beliefs lost inside it. `knowledge`
   * (the default) shows what the brain worked out plus the game it came from and
   * the turn it was derived from; `all` adds the episodic layer.
   */
  graph(limit = 250, focus: 'knowledge' | 'all' = 'knowledge'): { nodes: GraphNode[]; edges: GraphEdge[] } {
    type Row = { id: string; label: string; text: string; closed: boolean };
    const shape = `RETURN coalesce(n.id, n.key, n.text) AS id, labels(n)[0] AS label,
                   coalesce(n.title, n.text, n.name, n.id) AS text,
                   n.closedAt IS NOT NULL AS closed`;

    const derived = this.store.all<Row>(
      `MATCH (n) WHERE n:Fact OR n:Procedure OR n:Doctrine ${shape} LIMIT $limit`,
      { limit },
    );
    // In the knowledge view only the games a belief came from, not every game the
    // player ever sat in: fifteen unrelated sessions around two facts is noise
    // wearing a graph costume.
    const sessions = this.store.all<Row>(
      focus === 'all'
        ? `MATCH (n:Session) ${shape} LIMIT $limit`
        : `MATCH (x)-[:IN_SESSION]->(n:Session)
           WHERE x:Fact OR x:Procedure OR x:Doctrine
           ${shape} LIMIT $limit`,
      { limit },
    );

    // The episodes and entities a belief points at: the citation and the subject.
    const support = derived.length
      ? this.store.all<Row>(
          `MATCH (x)-[r]->(n)
           WHERE (x:Fact OR x:Procedure OR x:Doctrine) AND (n:Episode OR n:Entity)
           RETURN coalesce(n.id, n.key, n.text) AS id, labels(n)[0] AS label,
                  coalesce(n.title, n.text, n.name, n.id) AS text,
                  n.closedAt IS NOT NULL AS closed
           LIMIT $limit`,
          { limit },
        )
      : [];

    const chosen = new Map<string, Row>();
    for (const row of [...derived, ...sessions, ...support]) chosen.set(row.id, row);

    if (focus === 'all') {
      const rest = this.store.all<Row>(
        `MATCH (n) WHERE n:Episode OR n:Entity ${shape} LIMIT $limit`,
        { limit: Math.max(0, limit - chosen.size) },
      );
      for (const row of rest) chosen.set(row.id, row);
    }

    const nodes = [...chosen.values()];
    const ids = nodes.map((node) => node.id);
    // Ask for the edges between the nodes that were chosen, not for edges and then
    // a filter: a campaign store has 10,000 MENTIONS edges, so "first N edges,
    // then keep the ones you can draw" keeps nothing.
    const edges = ids.length
      ? this.store.all<{ source: string; target: string; type: string }>(
          `MATCH (a)-[r]->(b)
           WHERE coalesce(a.id, a.key, a.text) IN $ids AND coalesce(b.id, b.key) IN $ids
           RETURN coalesce(a.id, a.key, a.text) AS source,
                  coalesce(b.id, b.key) AS target, type(r) AS type
           LIMIT $limit`,
          { ids, limit: limit * 4 },
        )
      : [];
    return { nodes, edges };
  }

  /**
   * A node's provenance: the verbatim events behind it. This is the whole point
   * of `(:FROM)->(:Episode)` — a claim in the graph is never unattributable.
   */
  sourceEvents(
    id: string,
    window = 2,
  ): {
    id: string;
    label: string;
    text: string;
    closed: boolean;
    steps: string[];
    caveats: string[];
    events: EventRow[];
  } | undefined {
    const node = this.store.one<{
      id: string;
      label: string;
      text: string;
      closed: boolean;
      session: string | null;
      seq: number | null;
      steps: string[] | null;
      caveats: string[] | null;
    }>(
      `MATCH (n) WHERE coalesce(n.id, n.key) = $id
       OPTIONAL MATCH (n)-[:FROM]->(ep:Episode)
       RETURN coalesce(n.id, n.key) AS id, labels(n)[0] AS label,
              coalesce(n.title, n.text, n.name) AS text,
              n.closedAt IS NOT NULL AS closed,
              coalesce(ep.session, n.session) AS session,
              coalesce(ep.seq, n.seq) AS seq,
              coalesce(n.steps, []) AS steps,
              coalesce(n.caveats, []) AS caveats
       LIMIT 1`,
      { id },
    );
    if (!node) return undefined;
    const events =
      node.session && node.seq !== null
        ? this.transcripts.read(node.session, Math.max(0, node.seq - window), node.seq + window)
        : [];
    return {
      id: node.id,
      label: node.label,
      text: node.text ?? '',
      closed: Boolean(node.closed),
      steps: node.steps ?? [],
      caveats: node.caveats ?? [],
      events,
    };
  }

  stats() {
    return { player: this.player, ...this.store.stats(), events: this.transcripts.count() };
  }

  close(): void {
    this.store.close();
    this.transcripts.close();
  }

  // ---- internals --------------------------------------------------------

  /** Entity keys the caller passed, normalised (`7th-armoured` -> `unit/cw/7th-armoured` is the caller's job). */
  private entityKeys(entities: string[]): string[] {
    const keys = new Set<string>();
    for (const entity of entities) {
      const key = entity.trim().toLowerCase();
      if (key.length > 0) keys.add(key);
    }
    return [...keys];
  }

  private nextSeq(sessionId: string): number {
    const row = this.transcripts
      .read(sessionId, Number.MAX_SAFE_INTEGER - 1, Number.MAX_SAFE_INTEGER)
      .pop();
    const last = this.store.one<{ n: number }>(
      'MATCH (ep:Episode {session: $session}) RETURN coalesce(max(ep.seq), -1) AS n',
      { session: sessionId },
    )?.n;
    const events = row ? row.seq + 1 : 0;
    return Math.max(events, (last ?? -1) + 1);
  }

  /**
   * What a model should read about a finished session: the shape of it first
   * (what happened, what was refused, how the logistics went), then the moments
   * that teach something. A raw tail of the log mostly teaches arithmetic.
   */
  private digest(sessionId: string, maxChars: number): string {
    return sessionDigest(this.transcripts.read(sessionId, 0, Number.MAX_SAFE_INTEGER), maxChars);
  }
}

/**
 * What the reflector is shown of a session: the shape of it, then moments.
 *
 * The moments used to be "interesting rows first, then the rest, until the budget
 * runs out", which read well until a long game: 232 refusals, 223 of them the same
 * `Blocked`, filled the whole 8,000 characters with one sentence repeated, and the
 * reflector was asked what was reusable about eighty copies of "no legal move" and
 * answered, correctly, "nothing". A session that wrote six beliefs before the plan
 * layer existed wrote none after it, on a comparable record.
 *
 * So a moment is emitted once per gist — kind plus its words with the numbers taken
 * out — and says how often it recurred. The budget is then spread across the whole
 * session rather than spent on its first minutes, because the end of a game is where
 * the outcome and the attacks are.
 */
export function sessionDigest(rows: EventRow[], maxChars: number): string {
  const counts = new Map<string, number>();
  const refusals = new Map<string, number>();
  let convoys = 0;
  let tons = 0;
  let evaporated = 0;
  let fuel = 0;
  for (const row of rows) {
    counts.set(row.kind, (counts.get(row.kind) ?? 0) + 1);
    if (row.kind === 'convoy') {
      convoys += 1;
      tons += Number(/(\d+) tons/.exec(row.text)?.[1] ?? 0);
    }
    if (row.kind === 'evaporation') {
      evaporated += 1;
      fuel += Number(/lost (\d+) fuel/.exec(row.text)?.[1] ?? 0);
    }
    if (row.kind === 'refusal') {
      // Recall gets a sentence, not a search box — same here: the *kind* of
      // refusal ("ImpassableHex", "NoFuel") is the pattern worth counting, not
      // the 200-character explanation attached to one instance of it.
      const tail = row.text.split('refused')[1] ?? row.text;
      const reason = /([A-Z][A-Za-z]+):/.exec(tail)?.[1] ?? tail.replace(/^[^A-Za-z]*/, '').slice(0, 48);
      refusals.set(reason, (refusals.get(reason) ?? 0) + 1);
    }
  }

  const shape = [
    `events: ${rows.length}`,
    convoys > 0 ? `convoys: ${convoys} delivering ${tons} tons` : null,
    evaporated > 0 ? `evaporation: ${evaporated} events, ${fuel} fuel lost` : null,
    counts.size > 0 ? `kinds: ${[...counts.entries()].map(([kind, n]) => `${kind} ${n}`).join(', ')}` : null,
    refusals.size > 0
      ? `refusals: ${[...refusals.entries()].map(([reason, n]) => `${n}x ${reason}`).join('; ')}`
      : 'refusals: none',
  ]
    .filter(Boolean)
    .join('\n');

  // One moment per gist, with a count, in the order they first happened. Numbers
  // are stripped so "unit 7 has no legal move" and "unit 12 has no legal move"
  // are one lesson rather than two hundred moments.
  const gists: { line: string; n: number; interesting: boolean }[] = [];
  const index = new Map<string, number>();
  for (const row of rows) {
    const interesting = /refus|illegal|note|eliminat|reflection|victory/i.test(row.kind);
    const gist = `${row.kind}|${collapse(row.text, 80).toLowerCase().replace(/[0-9]+/g, '#')}`;
    const at = index.get(gist);
    if (at !== undefined) {
      gists[at].n += 1;
      continue;
    }
    index.set(gist, gists.length);
    gists.push({
      line: `#${row.seq} [${row.kind}${row.turn ? ` t${row.turn}` : ''}${row.side ? ` ${row.side}` : ''}] ${row.text}`,
      n: 1,
      interesting,
    });
  }

  // Lessons first, then the body of the game — but walk each pass evenly, so a
  // session is represented from its first week to its last.
  const ordered = [...gists.filter((g) => g.interesting), ...gists.filter((g) => !g.interesting)];
  const out: string[] = [];
  let used = shape.length;
  const stride = Math.max(1, Math.ceil(ordered.length / 400));
  for (let i = 0; i < ordered.length; i += stride) {
    const { line, n } = ordered[i];
    const text = n > 1 ? `${line} (×${n})` : line;
    if (used + text.length > maxChars) break;
    out.push(text);
    used += text.length + 1;
  }
  return `${shape}\n\nmoments:\n${out.join('\n')}`;
}

interface VectorRow {
  kind: string;
  text: string | null;
  /** Cosine similarity as the index reports it; the floor below compares against it. */
  score?: number;
  id: string;
  steps: string[] | null;
  caveats: string[] | null;
  session: string | null;
  seq: number | null;
}

interface Extraction {
  reusable: boolean;
  why?: string;
  procedures?: { title: string; steps: string[]; caveats?: string[]; about?: string[] }[];
  doctrines?: { text: string; about?: string[] }[];
  facts?: { text: string; slot?: string; about?: string[]; validFrom?: string }[];
}

const EXTRACT_SYSTEM = `You keep an agent's long-term memory. You are shown a session's event log and asked whether anything in it is worth keeping for a future session.

Be strict. Most sessions teach nothing reusable; say so. The valuable thing is almost never a measurement — it is the *method* by which a measurement was obtained, including its caveats, so a later session can adapt it instead of rediscovering it.

Reply with JSON only:
{
  "reusable": boolean,
  "why": "one sentence",
  "procedures": [{"title": "...", "steps": ["..."], "caveats": ["..."], "about": ["entity/key"]}],
  "doctrines": [{"text": "a durable heuristic", "about": ["entity/key"]}],
  "facts": [{"text": "a stable fact", "slot": "optional/slot/key", "about": ["entity/key"]}]
}

Entity keys look like "unit/cw/7th-armoured", "hex/C4023", "concept/supply-range". Never invent measurements that the log does not show.`;

function normalizeKind(label: string): Pointer['kind'] {
  const lower = (label ?? '').toLowerCase();
  if (lower === 'procedure') return 'procedure';
  if (lower === 'doctrine') return 'doctrine';
  if (lower === 'episode' || lower === 'session') return 'episode';
  return 'fact';
}

function cite(session: string | null, seq: number | null): string {
  if (!session) return '';
  return seq === null || seq === undefined ? session : `${session}#${seq}`;
}

function renderBlock(pointers: Pointer[]): string {
  if (pointers.length === 0) return '';
  const lines: string[] = ['[MEMORY]'];
  const seen = new Set<string>();
  // A method beats its instances: when the brain has a procedure or a fact, one
  // example row is context and four are clutter that pushes the caveats out of
  // the block.
  const hasKnowledge = pointers.some((p) => p.kind !== 'transcript' && p.kind !== 'episode');
  let examples = hasKnowledge ? 1 : 3;
  let used = 0;
  for (const pointer of pointers) {
    // Collapse near-identical rows: "convoy delivered 16000 tons" and "…9000 tons"
    // are one memory, and a block of five of them teaches nothing.
    // FTS highlights its matches with brackets, so the same sentence arrives in
    // two shapes; strip them before deciding it is the same memory.
    const shape = collapse(pointer.text)
      .toLowerCase()
      .replace(/[[\]]/g, '')
      .replace(/[0-9]+/g, '#')
      .slice(0, 80);
    if (seen.has(shape)) continue;
    if (pointer.kind === 'transcript') {
      if (examples <= 0) continue;
      examples -= 1;
    }
    seen.add(shape);
    const label = pointer.kind === 'transcript' ? 'log' : pointer.kind;
    const detail =
      pointer.kind === 'procedure' && pointer.steps?.length
        ? `${pointer.text} -> ${pointer.steps.join('; ')}${pointer.caveats?.length ? ` (caveats: ${pointer.caveats.join('; ')})` : ''}`
        : pointer.text;
    // A procedure's steps are the value: give them room the log does not need.
    const room = pointer.kind === 'transcript' ? 200 : pointer.kind === 'procedure' ? 900 : 460;
    const line = `- ${label}: ${collapse(detail, room)}${pointer.citation ? ` (${pointer.citation})` : ''}`;
    if (used + line.length > MAX_BLOCK_CHARS) break;
    lines.push(line);
    used += line.length + 1;
  }
  return lines.length > 1 ? lines.join('\n') : '';
}

/** One line, no newlines, cut on a boundary so a step is never severed mid-word. */
function collapse(text: string, max = 260): string {
  const flat = text.replace(/\s+/g, ' ').trim();
  if (flat.length <= max) return flat;
  const clipped = flat.slice(0, max - 1);
  // Prefer the end of a step, then the end of a word.
  const semicolon = clipped.lastIndexOf('; ');
  const space = clipped.lastIndexOf(' ');
  const cut = semicolon > max * 0.6 ? semicolon + 1 : space > 0 ? space : clipped.length;
  return `${clipped.slice(0, cut).trimEnd()}…`;
}

function slug(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 60);
}

export interface GraphNode {
  id: string;
  label: string;
  text: string;
  /** A superseded belief is still shown, drawn as closed, never served by recall. */
  closed?: boolean;
}

export interface GraphEdge {
  source: string;
  target: string;
  type: string;
}
