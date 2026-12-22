// What a new player or provider needs before it can be saved. Saved players never change,
// so every game a name has played was played with the same settings.
import type { PlayerInfo, ProviderProfileInfo } from './types';

export interface ProviderDraft {
  id: string;
  name: string;
  provider: string;
  base_url: string;
  api_key: string;
  existing: boolean;
  has_key: boolean;
}

export interface PlayerDraft {
  key: number;
  /** Left empty, it follows the name. */
  id: string;
  name: string;
  model: string;
  reasoning_effort: string;
  temperature: string;
  max_tokens: string;
  json_mode: boolean;
  /** "off", or how it recalls past games. */
  memory_mode: string;
  memory_id: string;
}

export const PROVIDERS = [
  { value: 'OpenAiCompatible', label: 'OpenAI-compatible' },
  { value: 'OpenAi', label: 'OpenAI' },
  { value: 'Anthropic', label: 'Anthropic' },
  { value: 'Mock', label: 'Mock (no network)' },
];

export const EFFORTS = [
  { value: 'minimal', label: 'Minimal' },
  { value: 'low', label: 'Low' },
  { value: 'medium', label: 'Medium' },
  { value: 'high', label: 'High' },
  { value: 'none', label: 'None' },
  { value: '', label: 'Default' },
];

const validId = (id: string): boolean => !id.startsWith('.') && !id.includes('..') && /^[A-Za-z0-9._-]{1,80}$/.test(id);
const ID_RULE = "can use up to 80 letters, digits, '-', '_' or '.', with no '..'.";

export const newProviderDraft = (): ProviderDraft => ({
  id: '', name: '', provider: 'OpenAiCompatible', base_url: '', api_key: '', existing: false, has_key: false,
});

export const providerDraftFrom = (profile: ProviderProfileInfo): ProviderDraft => ({
  id: profile.id,
  name: profile.name ?? '',
  provider: profile.provider,
  base_url: profile.base_url ?? '',
  api_key: '',
  existing: true,
  has_key: profile.has_api_key,
});

export function providerProblem(d: ProviderDraft): string {
  const id = d.id.trim();
  if (!id) return 'Enter a profile ID.';
  return validId(id) ? '' : `The profile ID ${ID_RULE}`;
}

export function providerPayload(d: ProviderDraft): Record<string, unknown> {
  const payload: Record<string, unknown> = {
    id: d.id.trim(),
    name: d.name.trim() || null,
    provider: d.provider,
    base_url: d.base_url.trim() || null,
  };
  if (d.api_key.trim()) payload.api_key = d.api_key.trim();
  return payload;
}

export const newPlayerDraft = (key: number, more: Partial<PlayerDraft> = {}): PlayerDraft => ({
  key, id: '', name: '', model: '', reasoning_effort: 'minimal', temperature: '0', max_tokens: '', json_mode: false, memory_mode: 'both', memory_id: '', ...more,
});

/** The server keeps temperatures as 32-bit floats, so 0.7 comes back with a tail. */
export const tidy = (n: number): string => String(Number(n.toFixed(3)));

/** A saved player's settings for a new one, which gets its own name and memory. */
export const copyOf = (p: PlayerInfo, key: number): PlayerDraft =>
  newPlayerDraft(key, {
    model: p.model,
    reasoning_effort: p.thinking.reasoning_effort ?? '',
    temperature: tidy(p.thinking.temperature),
    max_tokens: p.thinking.max_tokens ? String(p.thinking.max_tokens) : '',
    json_mode: p.thinking.json_mode ?? false,
    memory_mode: p.memory?.mode ?? 'off',
  });

export const idFromName = (name: string): string =>
  name
    .toLowerCase()
    .replace(/[^a-z0-9._]+/g, '-')
    .replace(/\.{2,}/g, '.')
    .replace(/^[-.]+/, '')
    .slice(0, 80)
    .replace(/-+$/, '');

export const draftId = (d: PlayerDraft): string => d.id.trim() || idFromName(d.name);

/** The first draft that can't be saved, and why. `played` names everyone with a finished game. */
export function playerProblem(drafts: PlayerDraft[], saved: PlayerInfo[], played: string[], mock: boolean): [PlayerDraft, string] | null {
  const ids = new Set(saved.map((p) => p.id));
  const names = new Set(saved.map((p) => p.name));
  const past = new Set(played);
  const pastIds = new Set(played.map(idFromName));
  for (const d of drafts) {
    const id = draftId(d);
    const name = d.name.trim() || id;
    if (!name) return [d, 'Give the player a name.'];
    if (!id) return [d, `Enter an ID for ${name}.`];
    if (!validId(id)) return [d, `Player ID "${id}" ${ID_RULE}`];
    if (names.has(name)) return [d, `There is already a player called ${name}. Choose another name.`];
    if (past.has(name)) return [d, `${name} has already played games, and results are kept by name. Choose another name.`];
    if (ids.has(id)) return [d, `Player ID "${id}" is already in use.`];
    if (pastIds.has(id)) return [d, `Player ID "${id}" belonged to a player with past games. Choose another ID.`];
    ids.add(id);
    names.add(name);
    if (!d.model.trim() && !mock) return [d, `Choose or type a model for ${name}.`];
    if (!Number.isFinite(Number(d.temperature || 0))) return [d, `The temperature for ${name} must be a number.`];
    const most = Number(d.max_tokens);
    if (d.max_tokens.trim() && (!Number.isInteger(most) || most <= 0)) return [d, `Max tokens for ${name} must be a positive whole number.`];
    const memory = d.memory_id.trim();
    if (d.memory_mode !== 'off' && memory && !validId(memory)) return [d, `The memory ID for ${name} ${ID_RULE}`];
  }
  return null;
}

export function playerPayload(d: PlayerDraft, providerId: string): Record<string, unknown> {
  const id = draftId(d);
  const payload: Record<string, unknown> = {
    id,
    provider_id: providerId,
    model: d.model.trim() || 'mock',
    temperature: Number(d.temperature || 0),
  };
  if (d.name.trim()) payload.name = d.name.trim();
  if (d.reasoning_effort) payload.reasoning_effort = d.reasoning_effort;
  if (d.max_tokens.trim()) payload.max_tokens = Number(d.max_tokens);
  if (d.json_mode) payload.json_mode = true;
  if (d.memory_mode !== 'off') {
    payload.memory = d.memory_id.trim() || id;
    payload.memory_mode = d.memory_mode;
  }
  return payload;
}
