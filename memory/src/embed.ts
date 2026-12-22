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
  /**
   * Score below which a neighbour is not about the query. The store scores a
   * neighbour `(1 + cosine) / 2`, so unrelated text is at 0.5 or above, not 0.
   *
   * Models differ in how much affinity they assign to unrelated text: bge-small
   * puts any two sentences of English at ~0.7, so a nearest-neighbour search over
   * four facts always returns three of them, and a query about petrol comes back
   * holding a note about impassable terrain. A per-embedder floor is what turns
   * "nearest" into "related".
   */
  readonly relevanceFloor: number;
  /** `as` matters to models that expect a search query to be marked as one. */
  embed(texts: string[], as?: 'document' | 'query'): Promise<number[][]>;
}

export interface OpenAiEmbedderOptions {
  baseUrl: string;
  apiKey?: string;
  model: string;
  dim: number;
  timeoutMs?: number;
  /** Overrides `DEFAULT_OPENAI_FLOOR`; the right value depends on the model. */
  relevanceFloor?: number;
  /**
   * Put before a query and never before stored text, for a model trained that way
   * (qwen3-embedding). It is not part of the id: stored vectors do not depend on it.
   */
  queryPrefix?: string;
}

/** Cosine 0.3, which is what text-embedding-3-small needs to stop returning everything. */
const DEFAULT_OPENAI_FLOOR = 0.65;

/** Thrown when the endpoint disagrees with the configured dimension. */
export class EmbeddingDimError extends Error {}

export function openAiEmbedder(options: OpenAiEmbedderOptions): Embedder {
  const base = options.baseUrl.replace(/\/$/, '');
  const timeout = options.timeoutMs ?? 20_000;
  return {
    id: `openai:${options.model}:${options.dim}`,
    dim: options.dim,
    relevanceFloor: options.relevanceFloor ?? DEFAULT_OPENAI_FLOOR,
    async embed(texts: string[], as: 'document' | 'query' = 'document'): Promise<number[][]> {
      if (texts.length === 0) return [];
      const input = as === 'query' && options.queryPrefix ? texts.map((text) => options.queryPrefix + text) : texts;
      const response = await fetch(`${base}/embeddings`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          ...(options.apiKey ? { authorization: `Bearer ${options.apiKey}` } : {}),
        },
        body: JSON.stringify({ model: options.model, input }),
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
    // Random-ish buckets: unrelated text has a cosine near 0. This is cosine 0.12.
    relevanceFloor: 0.56,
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

/**
 * Embeddings from a small ONNX model, run in this process.
 *
 * The gap between a 33M-parameter sentence embedder and a hosted one is nothing
 * like the gap between a small LLM and a frontier model: bge-small sits within a
 * few points of the hosted small models on retrieval, and here it embeds a short
 * text in a few milliseconds on a CPU. That is what makes an offline,
 * reproducible demo possible — the store committed to the repository was built
 * with the same weights a judge runs.
 *
 * The dependency is loaded lazily and by name, so a checkout without
 * `@huggingface/transformers` still runs (server.ts falls back to hashing).
 */
export interface LocalEmbedderOptions {
  model?: string;
  /** Override the reported dimension; only for a model whose output is truncated. */
  dim?: number;
}

const DEFAULT_LOCAL_MODEL = 'Xenova/bge-small-en-v1.5';

export async function localEmbedder(options: LocalEmbedderOptions = {}): Promise<Embedder> {
  const model = options.model ?? DEFAULT_LOCAL_MODEL;
  const transformers = (await import('@huggingface/transformers')) as {
    pipeline: (task: string, model: string, options?: Record<string, unknown>) => Promise<Extractor>;
  };
  const extract = await transformers.pipeline('feature-extraction', model, { dtype: 'fp32' });
  const probe = await extract(['dimension probe'], { pooling: 'mean', normalize: true });
  const dim = options.dim ?? probe.dims[1];

  return {
    id: `local:${model}:${dim}`,
    dim,
    // Measured on this store: a relevant procedure scored 0.85 against a task it
    // answers, unrelated ones 0.67-0.73.
    relevanceFloor: 0.76,
    async embed(texts: string[]): Promise<number[][]> {
      if (texts.length === 0) return [];
      const output = await extract(texts, { pooling: 'mean', normalize: true });
      const vectors: number[][] = [];
      for (let row = 0; row < output.dims[0]; row += 1) {
        vectors.push(Array.from(output.data.slice(row * dim, (row + 1) * dim)));
      }
      return vectors;
    },
  };
}

interface Extractor {
  (texts: string[], options: { pooling: 'mean'; normalize: boolean }): Promise<{ dims: number[]; data: Float32Array }>;
}
