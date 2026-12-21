/**
 * The graph schema, as Cypher.
 *
 * One domain (CNA today, anything later). Extension points are documented in
 * `docs/design.md`: a new domain adds `Entity` kinds and `Procedure` titles and
 * reuses the same five edge types, so nothing here needs editing to store a
 * different kind of knowledge.
 *
 * The model is deliberately small: every node is an atomic thing a session
 * produced, and every derived node carries `(:FROM)->(:Episode)`, so any claim
 * can be walked back to verbatim turns in the transcript store (L2).
 */

export const SCHEMA_VERSION = 1;

/** Uniqueness constraints make every write a MERGE on a stable key. */
export const CONSTRAINTS: string[] = [
  'CREATE CONSTRAINT entity_key IF NOT EXISTS FOR (e:Entity) REQUIRE e.key IS UNIQUE',
  'CREATE CONSTRAINT session_id IF NOT EXISTS FOR (s:Session) REQUIRE s.id IS UNIQUE',
  'CREATE CONSTRAINT episode_id IF NOT EXISTS FOR (ep:Episode) REQUIRE ep.id IS UNIQUE',
  'CREATE CONSTRAINT fact_id IF NOT EXISTS FOR (f:Fact) REQUIRE f.id IS UNIQUE',
  'CREATE CONSTRAINT procedure_id IF NOT EXISTS FOR (p:Procedure) REQUIRE p.id IS UNIQUE',
  'CREATE CONSTRAINT doctrine_id IF NOT EXISTS FOR (d:Doctrine) REQUIRE d.id IS UNIQUE',
  'CREATE INDEX fact_slot IF NOT EXISTS FOR (f:Fact) ON (f.slot)',
  'CREATE INDEX episode_session IF NOT EXISTS FOR (ep:Episode) ON (ep.session)',
];

/**
 * Vector indexes, one per embedded label. Relate fixes the dimension at index
 * creation, so a brain is pinned to the embedder it was built with — which is
 * why the embedder id is recorded in the `:Meta` node.
 */
export function vectorIndexes(dim: number): string[] {
  return [
    `CREATE VECTOR INDEX fact_embedding IF NOT EXISTS
       FOR (f:Fact) ON (f.embedding) WITH [f.closedAt]
       OPTIONS {indexConfig: {\`vector.dimensions\`: ${dim}, \`vector.similarity_function\`: 'cosine'}}`,
    `CREATE VECTOR INDEX procedure_embedding IF NOT EXISTS
       FOR (p:Procedure) ON (p.embedding) WITH [p.closedAt]
       OPTIONS {indexConfig: {\`vector.dimensions\`: ${dim}, \`vector.similarity_function\`: 'cosine'}}`,
    // Episodes were reachable only through the entities they mention, so a
    // question with no unit or hex in it ("how much tonnage came ashore in week
    // 19") could not see them at all.
    `CREATE VECTOR INDEX episode_embedding IF NOT EXISTS
       FOR (e:Episode) ON (e.embedding) WITH [e.closedAt]
       OPTIONS {indexConfig: {\`vector.dimensions\`: ${dim}, \`vector.similarity_function\`: 'cosine'}}`,
  ];
}

/**
 * Write one episode: the transcript slice, the entities it names, and the facts
 * the extractor drew from it. Facts sharing a `slot` supersede their predecessor
 * instead of overwriting it (see `SUPERSEDE` below).
 */
/** A session exists as soon as anything is written to it. */
export const ENSURE_SESSION = `
MERGE (s:Session {id: $id})
  ON CREATE SET s.startedAt = datetime($at), s.scenario = coalesce($scenario, 'ad hoc')`;

export const WRITE_EPISODE = `
MERGE (ep:Episode {id: $episode.id})
  ON CREATE SET ep.session = $episode.session,
                ep.kind = $episode.kind,
                ep.at = datetime($episode.at),
                ep.text = $episode.text,
                ep.seq = $episode.seq,
                ep.turn = $episode.turn,
                ep.embedding = CASE WHEN $episode.embedding IS NULL THEN NULL ELSE vector($episode.embedding, $dim, FLOAT32) END
  ON MATCH SET ep.text = $episode.text,
               ep.turn = coalesce($episode.turn, ep.turn),
               ep.seq = coalesce($episode.seq, ep.seq),
               ep.embedding = CASE WHEN $episode.embedding IS NULL THEN ep.embedding ELSE vector($episode.embedding, $dim, FLOAT32) END
WITH ep
MERGE (s:Session {id: $episode.session})
MERGE (s)-[:HAS_EPISODE]->(ep)
WITH ep
UNWIND $mentions AS m
  MERGE (e:Entity {key: m.key})
    ON CREATE SET e.name = m.name, e.kind = m.kind
  MERGE (ep)-[:MENTIONS]->(e)`;

/** Facts: cheap tier, expected to be superseded. */
export const WRITE_FACTS = `
UNWIND $facts AS f
MATCH (ep:Episode {id: $episodeId})
MERGE (x:Fact {id: f.id})
  ON CREATE SET x.text = f.text,
                x.slot = f.slot,
                x.validFrom = CASE WHEN f.validFrom IS NULL THEN NULL ELSE datetime(f.validFrom) END,
                x.recordedAt = datetime($at),
                x.embedding = CASE WHEN f.embedding IS NULL THEN NULL ELSE vector(f.embedding, $dim, FLOAT32) END
MERGE (x)-[:FROM]->(ep)
WITH x, f
UNWIND f.about AS key
  MATCH (e:Entity {key: key})
  MERGE (x)-[:ABOUT]->(e)`;

/**
 * Procedures: the durable tier. "How to derive it", not "what it measured".
 */
export const WRITE_PROCEDURES = `
UNWIND $procedures AS p
MATCH (ep:Episode {id: $episodeId})
MERGE (x:Procedure {id: p.id})
  ON CREATE SET x.title = p.title,
                x.steps = p.steps,
                x.caveats = p.caveats,
                x.recordedAt = datetime($at),
                x.embedding = CASE WHEN p.embedding IS NULL THEN NULL ELSE vector(p.embedding, $dim, FLOAT32) END
MERGE (x)-[:FROM]->(ep)
WITH x, p
UNWIND p.about AS key
  MATCH (e:Entity {key: key})
  MERGE (x)-[:ABOUT]->(e)`;

/** Doctrines: heuristics with no derivation of their own; they cite what supports them. */
export const WRITE_DOCTRINES = `
UNWIND $doctrines AS d
MATCH (ep:Episode {id: $episodeId})
WHERE NOT EXISTS { MATCH (:Doctrine {id: d.id}) }
CREATE (x:Doctrine {id: d.id, text: d.text, recordedAt: datetime($at)})
  -[:FROM]->(ep)`;

/**
 * Every derived node belongs to a game. `FROM` points at the episode it was
 * derived from, which is the citation, but a fact read on its own should still
 * answer "which game did you learn this in" - and a node with no edge at all is
 * indistinguishable from a bug.
 *
 * The session is in the id (`proc/<session>/<seq>/<slug>`), so the link does not
 * depend on the episode surviving a re-import.
 */
export const LINK_DERIVED = `
UNWIND $links AS l
MATCH (x) WHERE coalesce(x.id, x.key) = l.id
MATCH (s:Session {id: l.session})
MERGE (x)-[:IN_SESSION]->(s)`;

/**
 * A correction closes its predecessor and links forward. Nothing is deleted, so
 * "what did the agent believe on turn 5" stays answerable.
 */
export const SUPERSEDE = `
UNWIND $slots AS s
MATCH (new:Fact {id: s.id})
MATCH (old:Fact)
WHERE old.slot = s.slot AND old <> new AND old.closedAt IS NULL AND old.recordedAt <= new.recordedAt
SET old.validTo = new.validFrom, old.closedAt = new.recordedAt
MERGE (new)-[:SUPERSEDES]->(old)
WITH new, old
OPTIONAL MATCH (old)-[:FROM]->(oldEp:Episode)
SET oldEp.closedAt = new.recordedAt
RETURN new.id AS id, old.id AS replaced`;

/** Entity-anchored lookup: what do I already know about these things? */
export const RECALL_BY_ENTITY = `
MATCH (e:Entity)<-[:ABOUT|MENTIONS]-(n)
WHERE e.key IN $keys AND (n.closedAt IS NULL)
OPTIONAL MATCH (n)-[:FROM]->(ep:Episode)
RETURN labels(n)[0] AS kind,
       coalesce(n.title, n.text) AS text,
       n.id AS id,
       coalesce(n.steps, []) AS steps,
       coalesce(n.caveats, []) AS caveats,
       coalesce(ep.id, n.id) AS episode,
       coalesce(ep.session, n.session) AS session,
       coalesce(ep.seq, n.seq) AS seq
LIMIT $limit`;
