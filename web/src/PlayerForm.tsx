// The provider and player forms, shared by the setup wizard and the players page.
import { useCallback, useMemo, useRef, useState } from 'react';
import { getJson, messageOf, sendJson, usePolled } from './data.ts';
import type { ReplayRow } from './data.ts';
import { MEMORY, MEMORY_MODES, memoryMode, memoryPhrase } from './league.ts';
import Picker from './Picker';
import { EFFORTS, idFromName, providerPayload, PROVIDERS } from './players.ts';
import type { PlayerDraft, ProviderDraft } from './players.ts';
import type { PlayerInfo, ProviderProfileInfo } from './types';

const MEMORY_CHOICES: Record<string, string> = { off: 'Off', transcript: 'Transcript', graph: 'Graph', both: 'Both' };

export function Glyph({ mode, width, stroke }: { mode: string; width: number; stroke: number }) {
  return (
    <svg viewBox="0 0 54 36" width={width} height={Math.round((width * 2) / 3)} aria-hidden="true" fill="none" stroke="currentColor" strokeWidth={stroke}>
      <rect x="2" y="2" width="50" height="32" />
      <path d={MEMORY[mode].glyph} />
    </svg>
  );
}

export function runsOn(p: PlayerInfo): string {
  const provider = p.provider_name ?? p.provider_id ?? p.provider;
  return [p.model === p.name ? '' : p.model, provider ? `runs on ${provider}` : '', memoryPhrase(memoryMode(p.memory?.mode))].filter(Boolean).join(', ');
}

/** Everyone with a finished game: a new player can't take one of their names. */
export function usePlayed(): string[] {
  const { value } = usePolled(() => getJson<ReplayRow[]>('/api/replays'));
  return useMemo(() => [...new Set((value ?? []).flatMap((r) => [r.axis.name, r.allied.name]))], [value]);
}

export async function saveProfile(draft: ProviderDraft): Promise<ProviderProfileInfo> {
  const payload = providerPayload(draft);
  const { provider } = draft.existing
    ? await sendJson<{ provider: ProviderProfileInfo }>('PUT', `/api/providers/${encodeURIComponent(draft.id.trim())}`, payload)
    : await sendJson<{ provider: ProviderProfileInfo }>('POST', '/api/providers', payload);
  return provider;
}

export interface Models {
  list: string[];
  status: 'idle' | 'loading' | 'ok' | 'error';
  text: string;
  reset: () => void;
  fetch: (from: ProviderDraft) => Promise<void>;
}

/** The models a provider offers. Only the latest request counts. */
export function useModels(): Models {
  const [state, setState] = useState<{ list: string[]; status: Models['status']; error: string }>({ list: [], status: 'idle', error: '' });
  const latest = useRef(0);
  const reset = useCallback(() => {
    latest.current += 1;
    setState({ list: [], status: 'idle', error: '' });
  }, []);
  const fetch = useCallback(async (from: ProviderDraft) => {
    latest.current += 1;
    const mine = latest.current;
    setState({ list: [], status: 'loading', error: '' });
    try {
      const body: Record<string, unknown> = { provider: from.provider };
      if (from.existing) body.provider_id = from.id.trim();
      if (from.base_url.trim()) body.base_url = from.base_url.trim();
      if (from.api_key.trim()) body.api_key = from.api_key.trim();
      const payload = await sendJson<{ models?: string[] }>('POST', '/api/provider/models', body);
      if (mine === latest.current) setState({ list: Array.isArray(payload.models) ? payload.models : [], status: 'ok', error: '' });
    } catch (e) {
      if (mine === latest.current) setState({ list: [], status: 'error', error: messageOf(e) });
    }
  }, []);
  const { list, status, error } = state;
  const text =
    status === 'loading'
      ? 'Fetching models…'
      : status === 'ok'
        ? `${list.length} ${list.length === 1 ? 'model' : 'models'} available`
        : status === 'error'
          ? `Couldn't list models: ${error}. You can still type a model ID.`
          : '';
  return { list, status, text, reset, fetch };
}

/** For inside a `.setup-fields` box. Edits that change what the models list would say pass `true`. */
export function ProviderFields({ draft, onEdit }: { draft: ProviderDraft; onEdit: (patch: Partial<ProviderDraft>, resetModels?: boolean) => void }) {
  const isMock = draft.provider === 'Mock';
  return (
    <>
      <Picker
        className="wide"
        label="Endpoint type"
        value={draft.provider}
        choices={PROVIDERS}
        onChange={(provider) => onEdit({ provider }, true)}
      />
      {!isMock && draft.provider !== 'Anthropic' && (
        <label className="wide">
          Base URL
          <input
            type="url"
            value={draft.base_url}
            placeholder={draft.provider === 'OpenAi' ? 'https://api.openai.com/v1' : 'https://opencode.ai/zen/go/v1'}
            onChange={(e) => onEdit({ base_url: e.target.value }, true)}
          />
        </label>
      )}
      {!isMock && (
        <label className="wide">
          API key
          <input
            type="password"
            autoComplete="off"
            value={draft.api_key}
            placeholder={draft.existing && draft.has_key ? 'Saved. Leave blank to keep it' : 'Optional for local endpoints'}
            onChange={(e) => onEdit({ api_key: e.target.value }, true)}
          />
        </label>
      )}
      <label>
        Display name
        <input value={draft.name} placeholder="Optional" onChange={(e) => onEdit({ name: e.target.value })} />
      </label>
      <label>
        Profile ID
        <input value={draft.id} placeholder="opencode" disabled={draft.existing} onChange={(e) => onEdit({ id: e.target.value })} />
      </label>
    </>
  );
}

export function PlayerFields({ draft, models, mock, onEdit }: { draft: PlayerDraft; models: Models; mock: boolean; onEdit: (patch: Partial<PlayerDraft>) => void }) {
  return (
    <>
      <div className="setup-fields">
        <Picker
          className="wide"
          label="Model"
          typed
          value={draft.model}
          placeholder={mock ? 'mock' : 'Choose or type a model ID'}
          choices={models.list.map((m) => ({ value: m, label: m }))}
          onChange={(model) => onEdit({ model })}
        />
        {models.status === 'error' && <p className="wide setup-hint" role="status">{models.text}</p>}
        <label>
          Name
          <input value={draft.name} onChange={(e) => onEdit({ name: e.target.value })} />
        </label>
        <label>
          Player ID
          <input value={draft.id} placeholder={idFromName(draft.name)} onChange={(e) => onEdit({ id: e.target.value })} />
        </label>
      </div>
      <fieldset>
        <legend>Memory of past games</legend>
        <div className="options">
          {MEMORY_MODES.map((mode) => (
            <label className="opt" key={mode}>
              <input type="radio" name="memory" checked={draft.memory_mode === mode} onChange={() => onEdit({ memory_mode: mode })} />
              <Glyph mode={mode} width={30} stroke={3.4} />
              {MEMORY_CHOICES[mode]}
            </label>
          ))}
        </div>
      </fieldset>
      <fieldset>
        <legend>Reasoning effort</legend>
        <div className="options">
          {EFFORTS.map((e) => (
            <label className="opt" key={e.label}>
              <input type="radio" name="effort" checked={draft.reasoning_effort === e.value} onChange={() => onEdit({ reasoning_effort: e.value })} />
              {e.label}
            </label>
          ))}
        </div>
      </fieldset>
      <details>
        <summary>Advanced settings</summary>
        <div className="setup-fields">
          <label>
            Temperature
            <input type="number" min="0" max="2" step="0.1" value={draft.temperature} onChange={(e) => onEdit({ temperature: e.target.value })} />
          </label>
          <label>
            Max tokens
            <input type="number" min="1" value={draft.max_tokens} placeholder="Optional" onChange={(e) => onEdit({ max_tokens: e.target.value })} />
          </label>
          <label>
            Memory ID
            <input
              value={draft.memory_id}
              disabled={draft.memory_mode === 'off'}
              placeholder="Same as player ID"
              onChange={(e) => onEdit({ memory_id: e.target.value })}
            />
          </label>
          <label className="check">
            <input type="checkbox" checked={draft.json_mode} onChange={(e) => onEdit({ json_mode: e.target.checked })} />
            Request JSON mode
          </label>
        </div>
      </details>
    </>
  );
}
