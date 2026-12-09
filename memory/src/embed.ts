/**
 * Embeddings, for the optional vector half of recall.
 *
 * Two providers: an OpenAI-compatible `/embeddings` endpoint (any hosted or
 * local server), and a deterministic hashing embedder that needs no network and
 * no model — the latter exists so tests, the committed demo store, and
 * offline judges all behave identically.
 *
 * A brain is pinned to the embedder's dimension when its vector index is
 * created, so the provider id is recorded next to the schema version.
 */

export interface Embedder {
  /** Stable id recorded with the store; changing it means a new store. */
  readonly id: string;
  readonly dim: number;
  embed(texts: string[]): Promise<number[][]>;
}

export interface OpenAiEmbedderOptions {
  baseUrl: string;
  apiKey?: string;
  model: string;
  dim: number;
  timeoutMs?: number;
}

/** Thrown when the endpoint disagrees with the configured dimension. */
export class EmbeddingDimError extends Error {}

export function openAiEmbedder(options: OpenAiEmbedderOptions): Embedder {
  const base = options.baseUrl.replace(/\/$/, '');
  const timeout = options.timeoutMs ?? 20_000;
  return {
    id: `openai:${options.model}:${options.dim}`,
    dim: options.dim,
    async embed(texts: string[]): Promise<number[][]> {
      if (texts.length === 0) return [];
      const response = await fetch(`${base}/embeddings`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          ...(options.apiKey ? { authorization: `Bearer ${options.apiKey}` } : {}),
        },
        body: JSON.stringify({ model: options.model, input: texts }),
        signal: AbortSignal.timeout(timeout),
      });
      if (!response.ok) {
        throw new Error(`embeddings failed: HTTP ${response.status} ${await response.text().catch(() => '')}`.trim());
      }
      const body = (await response.json()) as { data?: { embedding?: number[]; index?: number }[] };
      const rows = (body.data ?? []).slice().sort((a, b) => (a.index ?? 0) - (b.index ?? 0));
      const vectors = rows.map((row) => row.embedding ?? []);
      for (const vector of vectors) {
        if (vector.length !== options.dim) {
          throw new EmbeddingDimError(
            `embedder returned ${vector.length} dimensions, the brain was built for ${options.dim}`,
          );
        }
      }
      return vectors;
    },
  };
}

/**
 * Deterministic embeddings with no model: tokens are hashed into buckets and the
 * vector is L2-normalised. It is a bag of words, not semantics — good enough to
 * prove the plumbing, and honest about being weak.
 */
export function hashingEmbedder(dim = 256): Embedder {
  if (!Number.isInteger(dim) || dim <= 0) throw new Error('dim must be positive');
  return {
    id: `hash:${dim}`,
    dim,
    async embed(texts: string[]): Promise<number[][]> {
      return texts.map((text) => {
        const vector = new Array<number>(dim).fill(0);
        for (const token of text.toLowerCase().split(/[^\p{L}\p{N}_]+/u).filter(Boolean)) {
          vector[fnv(token) % dim] += 1;
        }
        const norm = Math.hypot(...vector) || 1;
        return vector.map((value) => value / norm);
      });
    },
  };
}

function fnv(text: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash;
}
