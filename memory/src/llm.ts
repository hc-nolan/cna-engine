/**
 * The one model call Engram needs: a cheap extractor that decides whether a
 * session taught something reusable.
 *
 * Deliberately OpenAI-compatible: one HTTP shape covers hosted endpoints, a
 * router (OpenRouter-style), and a local server, so the harness never depends on
 * a vendor SDK. Token usage is counted here, because "memory must not add
 * meaningful cost" is a claim we have to be able to show.
 */

export interface Usage {
  calls: number;
  promptTokens: number;
  completionTokens: number;
}

export interface Llm {
  readonly id: string;
  json<T>(system: string, user: string): Promise<T>;
  text(system: string, user: string): Promise<string>;
  usage(): Usage;
}

export interface OpenAiLlmOptions {
  baseUrl: string;
  apiKey?: string;
  model: string;
  temperature?: number;
  timeoutMs?: number;
  maxTokens?: number;
  /**
   * How much a reasoning model may think before answering, from
   * ENGRAM_LLM_REASONING. Unset means the gateway default, which is the right
   * answer for reflection: "is anything here reusable" is a judgement, and a
   * model asked to reach it in six tokens says no to everything. Play agents
   * (a different service) do run at `minimal`; see the harness.
   */
  reasoningEffort?: string;
  /** Extra request headers: some gateways route by session id or vendor header. */
  headers?: Record<string, string>;
}

export function openAiLlm(options: OpenAiLlmOptions): Llm {
  // Tolerate a base URL that already names the endpoint: an operator who pastes
  // `https://host/v1/chat/completions` should not get a 404 on every extraction.
  const base = options.baseUrl
    .replace(/\/$/, '')
    .replace(/\/chat\/completions$/, '');
  const timeout = options.timeoutMs ?? 60_000;
  const reasoningEffort =
    options.reasoningEffort ?? process.env.ENGRAM_LLM_REASONING;
  const usage: Usage = { calls: 0, promptTokens: 0, completionTokens: 0 };

  async function complete(system: string, user: string, jsonMode: boolean): Promise<string> {
    const response = await fetch(`${base}/chat/completions`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        ...(options.headers ?? {}),
        ...(options.apiKey ? { authorization: `Bearer ${options.apiKey}` } : {}),
      },
      body: JSON.stringify({
        model: options.model,
        temperature: options.temperature ?? 0,
        max_tokens: options.maxTokens ?? 1200,
        ...(reasoningEffort ? { reasoning_effort: reasoningEffort } : {}),
        ...(jsonMode ? { response_format: { type: 'json_object' } } : {}),
        messages: [
          { role: 'system', content: system },
          { role: 'user', content: user },
        ],
      }),
      signal: AbortSignal.timeout(timeout),
    });
    if (!response.ok) {
      throw new Error(`model call failed: HTTP ${response.status} ${await response.text().catch(() => '')}`.trim());
    }
    const body = (await response.json()) as {
      choices?: { message?: { content?: string } }[];
      usage?: { prompt_tokens?: number; completion_tokens?: number };
    };
    usage.calls += 1;
    usage.promptTokens += body.usage?.prompt_tokens ?? 0;
    usage.completionTokens += body.usage?.completion_tokens ?? 0;
    return body.choices?.[0]?.message?.content ?? '';
  }

  return {
    id: `openai:${options.model}`,
    usage: () => ({ ...usage }),
    async text(system, user) {
      return complete(system, user, false);
    },
    async json<T>(system: string, user: string): Promise<T> {
      const first = await complete(system, user, true);
      const parsed = parseJson<T>(first);
      if (parsed !== undefined) return parsed;
      // One repair attempt: ask for the same answer as strict JSON.
      const second = await complete(
        `${system}\n\nReply with a single JSON object and nothing else.`,
        `${user}\n\nYour previous reply was not valid JSON. Reply with the JSON object only.`,
        true,
      );
      const repaired = parseJson<T>(second);
      if (repaired === undefined) {
        throw new Error(`model did not return JSON: ${second.slice(0, 200)}`);
      }
      return repaired;
    },
  };
}

/** A scripted model for tests: give it the replies it should return, in order. */
export function fakeLlm(replies: (string | object)[]): Llm {
  let index = 0;
  const next = () => {
    const reply = replies[Math.min(index, replies.length - 1)];
    index += 1;
    return typeof reply === 'string' ? reply : JSON.stringify(reply);
  };
  return {
    id: 'fake',
    usage: () => ({ calls: index, promptTokens: 0, completionTokens: 0 }),
    async text() {
      return next();
    },
    async json<T>(): Promise<T> {
      return JSON.parse(next()) as T;
    },
  };
}

export function parseJson<T>(text: string): T | undefined {
  const trimmed = text.trim();
  const candidates = [trimmed];
  const fenced = trimmed.match(/```(?:json)?\s*([\s\S]*?)```/);
  if (fenced?.[1]) candidates.push(fenced[1].trim());
  const braces = trimmed.match(/\{[\s\S]*\}/);
  if (braces?.[0]) candidates.push(braces[0]);
  for (const candidate of candidates) {
    try {
      return JSON.parse(candidate) as T;
    } catch {
      // try the next shape
    }
  }
  return undefined;
}
