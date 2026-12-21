import { useCallback, useEffect, useRef, useState } from 'react';
import type { ProviderProfileInfo } from './types';

interface SetupWizardProps {
  existingPlayerIds: string[];
  onDone: () => void | Promise<void>;
  onCancel: () => void;
}

interface ProviderDraft {
  id: string;
  name: string;
  provider: string;
  base_url: string;
  api_key: string;
  existing: boolean;
  has_key: boolean;
}

interface PlayerDraft {
  key: number;
  id: string;
  name: string;
  model: string;
  customModel: boolean;
  reasoning_effort: string;
  temperature: string;
  max_tokens: string;
  json_mode: boolean;
  memory: boolean;
  memory_id: string;
  memory_mode: string;
}

interface CreatedPlayer {
  id: string;
  name: string;
  model: string;
}

const STEPS = ['Intro', 'Provider', 'Players', 'Done'];

const PROVIDERS = [
  { value: 'OpenAiCompatible', label: 'OpenAI-compatible' },
  { value: 'OpenAi', label: 'OpenAI' },
  { value: 'Anthropic', label: 'Anthropic' },
  { value: 'Mock', label: 'Mock (no network)' },
];

function providerLabel(value: string): string {
  return PROVIDERS.find((provider) => provider.value === value)?.label ?? value;
}

function newProviderDraft(): ProviderDraft {
  return {
    id: '',
    name: '',
    provider: 'OpenAiCompatible',
    base_url: '',
    api_key: '',
    existing: false,
    has_key: false,
  };
}

function providerDraftFrom(profile: ProviderProfileInfo): ProviderDraft {
  return {
    id: profile.id,
    name: profile.name ?? '',
    provider: profile.provider,
    base_url: profile.base_url ?? '',
    api_key: '',
    existing: true,
    has_key: profile.has_api_key,
  };
}

function newPlayerDraft(key: number, model = ''): PlayerDraft {
  return {
    key,
    id: '',
    name: '',
    model,
    customModel: false,
    reasoning_effort: 'minimal',
    temperature: '0',
    max_tokens: '',
    json_mode: false,
    memory: true,
    memory_id: '',
    memory_mode: 'both',
  };
}

export default function SetupWizard({ existingPlayerIds, onDone, onCancel }: SetupWizardProps) {
  const [stage, setStage] = useState(0);
  const [providers, setProviders] = useState<ProviderProfileInfo[]>([]);
  const [providerDraft, setProviderDraft] = useState<ProviderDraft>(newProviderDraft);
  const [providerError, setProviderError] = useState('');
  const [savingProvider, setSavingProvider] = useState(false);
  const [catalog, setCatalog] = useState<string[]>([]);
  const [catalogStatus, setCatalogStatus] = useState<'idle' | 'loading' | 'ok' | 'error'>('idle');
  const [catalogError, setCatalogError] = useState('');
  const [playerDrafts, setPlayerDrafts] = useState<PlayerDraft[]>(() => [newPlayerDraft(1)]);
  const [playersError, setPlayersError] = useState('');
  const [savingPlayers, setSavingPlayers] = useState(false);
  const [createdPlayers, setCreatedPlayers] = useState<CreatedPlayer[]>([]);
  const [entering, setEntering] = useState(false);
  const nextDraftKey = useRef(2);

  useEffect(() => {
    let cancelled = false;
    fetch('/api/providers')
      .then((response) => response.json())
      .then((data) => {
        if (cancelled) return;
        const list: ProviderProfileInfo[] = data.providers ?? [];
        setProviders(list);
        if (list.length > 0) setProviderDraft(providerDraftFrom(list[0]));
      })
      .catch(() => {
        if (!cancelled) setProviderError('Could not load saved provider profiles.');
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const resetCatalog = useCallback(() => {
    setCatalog([]);
    setCatalogError('');
    setCatalogStatus('idle');
  }, []);

  const editProvider = useCallback(
    (patch: Partial<ProviderDraft>, resetModels = false) => {
      setProviderDraft((current) => ({ ...current, ...patch }));
      if (resetModels) resetCatalog();
    },
    [resetCatalog],
  );

  const fetchCatalog = useCallback(async (draft: ProviderDraft) => {
    setCatalogStatus('loading');
    setCatalogError('');
    try {
      const body: Record<string, unknown> = { provider: draft.provider };
      if (draft.existing) body.provider_id = draft.id.trim();
      if (draft.base_url.trim()) body.base_url = draft.base_url.trim();
      if (draft.api_key.trim()) body.api_key = draft.api_key.trim();
      const response = await fetch('/api/provider/models', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) {
        setCatalog([]);
        setCatalogError(payload.error ?? `could not load models (${response.status})`);
        setCatalogStatus('error');
        return;
      }
      const models: string[] = Array.isArray(payload.models) ? payload.models : [];
      setCatalog(models);
      setCatalogStatus('ok');
    } catch {
      setCatalog([]);
      setCatalogError('could not reach the server');
      setCatalogStatus('error');
    }
  }, []);

  useEffect(() => {
    if (stage !== 2 || catalogStatus !== 'idle') return;
    void fetchCatalog(providerDraft);
  }, [stage, catalogStatus, fetchCatalog, providerDraft]);

  useEffect(() => {
    if (stage !== 2 || catalogStatus !== 'ok' || catalog.length !== 1) return;
    const onlyModel = catalog[0];
    setPlayerDrafts((drafts) =>
      drafts.map((draft) => (draft.model ? draft : { ...draft, model: onlyModel, customModel: false })),
    );
  }, [stage, catalogStatus, catalog]);

  const selectProvider = (value: string) => {
    setProviderError('');
    resetCatalog();
    if (value === '__new__') {
      setProviderDraft(newProviderDraft());
      return;
    }
    const profile = providers.find((item) => item.id === value);
    if (profile) setProviderDraft(providerDraftFrom(profile));
  };

  const goToPlayers = async () => {
    setProviderError('');
    const id = providerDraft.id.trim();
    if (!id) {
      setProviderError('Provider ID is required.');
      return;
    }
    if (id.startsWith('.') || id.includes('..') || !/^[A-Za-z0-9._-]+$/.test(id)) {
      setProviderError("Provider ID can use letters, digits, '-', '_' or '.', with no '..'.");
      return;
    }
    const payload: Record<string, unknown> = {
      id,
      name: providerDraft.name.trim() || null,
      provider: providerDraft.provider,
      base_url: providerDraft.base_url.trim() || null,
    };
    if (providerDraft.api_key.trim()) payload.api_key = providerDraft.api_key.trim();
    setSavingProvider(true);
    try {
      const response = await fetch(
        providerDraft.existing
          ? `/api/providers/${encodeURIComponent(id)}`
          : '/api/providers',
        {
          method: providerDraft.existing ? 'PUT' : 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload),
        },
      );
      const body = await response.json().catch(() => ({}));
      if (!response.ok) {
        setProviderError(body.error ?? `could not save provider (${response.status})`);
        return;
      }
      const saved: ProviderProfileInfo = body.provider;
      setProviders((current) => {
        const idx = current.findIndex((item) => item.id === saved.id);
        if (idx < 0) return [...current, saved];
        const next = [...current];
        next[idx] = saved;
        return next;
      });
      setProviderDraft(providerDraftFrom(saved));
      setPlayersError('');
      setStage(2);
    } catch {
      setProviderError('Could not reach the server to save the provider.');
    } finally {
      setSavingProvider(false);
    }
  };

  const updatePlayerDraft = (key: number, patch: Partial<PlayerDraft>) => {
    setPlayerDrafts((drafts) =>
      drafts.map((draft) => (draft.key === key ? { ...draft, ...patch } : draft)),
    );
  };

  const addPlayerDraft = () => {
    const model = catalog.length === 1 ? catalog[0] : '';
    setPlayerDrafts((drafts) => [...drafts, newPlayerDraft(nextDraftKey.current++, model)]);
  };

  const removePlayerDraft = (key: number) => {
    setPlayerDrafts((drafts) =>
      drafts.length > 1 ? drafts.filter((draft) => draft.key !== key) : drafts,
    );
  };

  const validatePlayers = (): string | null => {
    const seen = new Set(existingPlayerIds);
    for (const draft of playerDrafts) {
      const id = draft.id.trim();
      if (!id) return 'Every player needs an ID.';
      if (id.startsWith('.') || id.includes('..') || !/^[A-Za-z0-9._-]+$/.test(id)) {
        return `Player ID "${id}" can use letters, digits, '-', '_' or '.', with no '..'.`;
      }
      if (seen.has(id)) return `Player ID "${id}" is already in use.`;
      seen.add(id);
      if (!draft.model.trim() && providerDraft.provider !== 'Mock') {
        return `Choose or enter a model for player "${id}".`;
      }
      if (!Number.isFinite(Number(draft.temperature || 0))) {
        return `Temperature for player "${id}" must be a number.`;
      }
      if (draft.max_tokens.trim()) {
        const maxTokens = Number(draft.max_tokens);
        if (!Number.isInteger(maxTokens) || maxTokens <= 0) {
          return `Max tokens for player "${id}" must be a positive whole number.`;
        }
      }
      if (draft.memory && draft.memory_id.trim()) {
        const memory = draft.memory_id.trim();
        if (memory.startsWith('.') || memory.includes('..') || !/^[A-Za-z0-9._-]+$/.test(memory)) {
          return `Memory ID for player "${id}" can use letters, digits, '-', '_' or '.', with no '..'.`;
        }
      }
    }
    return null;
  };

  const finishPlayers = async () => {
    setPlayersError('');
    const problem = validatePlayers();
    if (problem) {
      setPlayersError(problem);
      return;
    }
    setSavingPlayers(true);
    const created: CreatedPlayer[] = [];
    try {
      for (const draft of playerDrafts) {
        const id = draft.id.trim();
        const payload: Record<string, unknown> = {
          id,
          provider_id: providerDraft.id.trim(),
          model: draft.model.trim() || (providerDraft.provider === 'Mock' ? 'mock' : ''),
          temperature: Number(draft.temperature || 0),
        };
        if (draft.name.trim()) payload.name = draft.name.trim();
        if (draft.reasoning_effort) payload.reasoning_effort = draft.reasoning_effort;
        if (draft.max_tokens.trim()) payload.max_tokens = Number(draft.max_tokens);
        if (draft.json_mode) payload.json_mode = true;
        if (draft.memory) {
          payload.memory = draft.memory_id.trim() || id;
          payload.memory_mode = draft.memory_mode;
        }
        const response = await fetch('/api/players', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload),
        });
        const body = await response.json().catch(() => ({}));
        if (!response.ok) {
          setPlayersError(
            `Could not create "${id}": ${body.error ?? `server returned ${response.status}`}`,
          );
          if (created.length > 0) {
            const createdIds = new Set(created.map((player) => player.id));
            setPlayerDrafts((drafts) =>
              drafts.filter((item) => !createdIds.has(item.id.trim())),
            );
          }
          return;
        }
        created.push({
          id,
          name: draft.name.trim() || id,
          model: payload.model as string,
        });
      }
      setCreatedPlayers(created);
      setStage(3);
    } catch {
      setPlayersError('Could not reach the server to create the players.');
    } finally {
      setSavingPlayers(false);
    }
  };

  const enterApp = async () => {
    setEntering(true);
    try {
      await onDone();
    } finally {
      setEntering(false);
    }
  };

  return (
    <div className="wizard-screen">
      <div className="wizard">
        <div className="wizard-head">
          <div>
            <h1>Campaign for North Africa</h1>
            <span className="wizard-kicker">SETUP</span>
          </div>
          {stage < 3 && (
            <button className="btn tiny" type="button" onClick={onCancel}>
              Skip setup
            </button>
          )}
        </div>

        <ol className="wizard-steps">
          {STEPS.map((label, index) => (
            <li
              key={label}
              className={index === stage ? 'active' : index < stage ? 'done' : ''}
            >
              <span className="wizard-step-num">{index + 1}</span>
              {label}
            </li>
          ))}
        </ol>

        {stage === 0 && (
          <div className="wizard-body">
            <h2>Set up your campaign</h2>
            <p className="modal-sub">
              <a
                href="https://en.wikipedia.org/wiki/The_Campaign_for_North_Africa"
                target="_blank"
                rel="noreferrer"
              >
                The Campaign for North Africa
              </a>{' '}
              is a 1978 board wargame simulating the North African campaign of the Second World
              War, famous for its enormous scale, logistics detail, and playtime measured in
              thousands of hours. It is notorious for details like Italian units needing water to
              cook pasta, and for being built as a simulation rather than a conventionally balanced
              game. That makes it an unusual test of whether a model can reason about a messy,
              interdependent system rather than optimize a clean game loop.
            </p>
            <p className="modal-sub">
              This project is an engine for agents to play CNA, forked from{' '}
              <a
                href="https://github.com/JacksonAHannan/cna-ai-benchmark"
                target="_blank"
                rel="noreferrer"
              >
                JacksonAHannan/cna-ai-benchmark
              </a>{' '}
              with additional customizations:
            </p>
            <ul className="wizard-list">
              <li>Build persistent player profiles.</li>
              <li>
                Choose which type of memory (if any) your players use to see which works better.
              </li>
              <li>
                Leaderboards and tournaments to see which agents, prompts, and/or memory systems
                work better.
              </li>
            </ul>
            <p className="modal-sub">
              <b>Ultimate goals:</b>
            </p>
            <ol className="wizard-list">
              <li>
                Determine if it is even possible to “be good at” CNA, given it was not made with
                typical game-system design in mind.
              </li>
              <li>
                Determine if certain memory systems make agents better at the game — a mostly
                unrelated look at the recent debate around LLM agent memory systems (namely, people
                proclaiming that “no memory system” is better than a memory system).
              </li>
            </ol>
            <div className="modal-actions">
              <button className="btn primary" type="button" onClick={() => setStage(1)}>
                Get started
              </button>
            </div>
          </div>
        )}

        {stage === 1 && (
          <div className="wizard-body">
            <h2>Provider</h2>
            <p className="modal-sub">
              A provider profile stores the endpoint type, base URL and key. Players reference it
              by profile ID, so you can reuse the same provider across games.
            </p>
            <div className="builder-grid">
              {providers.length > 0 && (
                <label className="builder-field builder-wide">
                  <span>Saved provider profile</span>
                  <select
                    value={providerDraft.existing ? providerDraft.id : '__new__'}
                    onChange={(event) => selectProvider(event.target.value)}
                  >
                    <option value="__new__">＋ New provider profile</option>
                    {providers.map((profile) => (
                      <option key={profile.id} value={profile.id}>
                        {profile.name ? `${profile.name} (${profile.id})` : profile.id} ·{' '}
                        {providerLabel(profile.provider)}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label className="builder-field">
                <span>Profile ID</span>
                <input
                  value={providerDraft.id}
                  disabled={providerDraft.existing}
                  onChange={(event) => editProvider({ id: event.target.value })}
                  placeholder="opencode"
                />
              </label>
              <label className="builder-field">
                <span>Name</span>
                <input
                  value={providerDraft.name}
                  onChange={(event) => editProvider({ name: event.target.value })}
                  placeholder="optional display name"
                />
              </label>
              <label className="builder-field">
                <span>Provider</span>
                <select
                  value={providerDraft.provider}
                  onChange={(event) => editProvider({ provider: event.target.value }, true)}
                >
                  {PROVIDERS.map((provider) => (
                    <option key={provider.value} value={provider.value}>
                      {provider.label}
                    </option>
                  ))}
                </select>
              </label>
              {providerDraft.provider !== 'Mock' && providerDraft.provider !== 'Anthropic' && (
                <label className="builder-field builder-wide">
                  <span>Base URL</span>
                  <input
                    value={providerDraft.base_url}
                    onChange={(event) => editProvider({ base_url: event.target.value }, true)}
                    placeholder={
                      providerDraft.provider === 'OpenAi'
                        ? 'https://api.openai.com/v1'
                        : 'https://opencode.ai/zen/go/v1'
                    }
                  />
                </label>
              )}
              {providerDraft.provider === 'Anthropic' && (
                <p className="modal-sub builder-wide">
                  Anthropic uses its fixed Messages endpoint at https://api.anthropic.com.
                </p>
              )}
              {providerDraft.provider !== 'Mock' && (
                <label className="builder-field builder-wide">
                  <span>API key</span>
                  <input
                    type="password"
                    autoComplete="off"
                    value={providerDraft.api_key}
                    onChange={(event) => editProvider({ api_key: event.target.value }, true)}
                    placeholder={
                      providerDraft.existing && providerDraft.has_key
                        ? 'saved key — leave blank to keep'
                        : 'api key (optional for local endpoints)'
                    }
                  />
                </label>
              )}
            </div>
            <div className="wizard-catalog">
              <button
                className="btn"
                type="button"
                disabled={catalogStatus === 'loading'}
                onClick={() => void fetchCatalog(providerDraft)}
              >
                {catalogStatus === 'loading' ? 'Fetching models…' : 'Fetch model catalog'}
              </button>
              {catalogStatus === 'ok' && (
                <span className="wizard-ok">{catalog.length} models available</span>
              )}
              {catalogStatus === 'error' && (
                <span className="modal-warn">Could not list models: {catalogError}</span>
              )}
            </div>
            <p className="modal-sub">
              Models come from the provider&apos;s <code>/models</code> endpoint. If it cannot be
              reached, the next step still lets you enter a model ID by hand.
            </p>
            {providerError && <p className="modal-warn">{providerError}</p>}
            <div className="modal-actions">
              <button className="btn" type="button" onClick={() => setStage(0)}>
                Back
              </button>
              <button
                className="btn primary"
                type="button"
                disabled={savingProvider}
                onClick={() => void goToPlayers()}
              >
                {savingProvider ? 'Saving…' : 'Continue to players'}
              </button>
            </div>
          </div>
        )}

        {stage === 2 && (
          <div className="wizard-body">
            <h2>Players</h2>
            <p className="modal-sub">
              Provider: <b>{providerDraft.name || providerDraft.id}</b> ·{' '}
              {providerLabel(providerDraft.provider)}
              {providerDraft.base_url ? ` · ${providerDraft.base_url}` : ''}
            </p>
            <p className="modal-sub">
              Add as many players as you like. Each player can be assigned to either side when
              you start a game.
            </p>
            <div className="wizard-catalog">
              <button
                className="btn tiny"
                type="button"
                disabled={catalogStatus === 'loading'}
                onClick={() => void fetchCatalog(providerDraft)}
              >
                {catalogStatus === 'loading'
                  ? 'Loading models…'
                  : catalogStatus === 'ok'
                    ? 'Refresh model catalog'
                    : 'Fetch model catalog'}
              </button>
              {catalogStatus === 'ok' && (
                <span className="wizard-ok">{catalog.length} models loaded</span>
              )}
              {catalogStatus === 'error' && (
                <span className="modal-warn">
                  Catalog unavailable: {catalogError}. Enter model IDs manually below.
                </span>
              )}
            </div>
            <div className="wizard-player-list">
              {playerDrafts.map((draft, index) => {
                const inCatalog = catalog.includes(draft.model);
                const custom = draft.customModel || catalog.length === 0 || (draft.model !== '' && !inCatalog);
                return (
                  <div className="wizard-player-card" key={draft.key}>
                    <div className="wizard-player-card-head">
                      <span>Player {index + 1}</span>
                      {playerDrafts.length > 1 && (
                        <button
                          className="btn tiny"
                          type="button"
                          onClick={() => removePlayerDraft(draft.key)}
                        >
                          Remove
                        </button>
                      )}
                    </div>
                    <div className="builder-grid">
                      <label className="builder-field">
                        <span>ID</span>
                        <input
                          value={draft.id}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { id: event.target.value })
                          }
                          placeholder={index === 0 ? 'glm-allied' : 'glm-axis'}
                        />
                      </label>
                      <label className="builder-field">
                        <span>Name</span>
                        <input
                          value={draft.name}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { name: event.target.value })
                          }
                          placeholder="optional display name"
                        />
                      </label>
                      <label className="builder-field builder-wide">
                        <span>Model</span>
                        {catalog.length > 0 && (
                          <select
                            value={custom ? '__custom__' : draft.model}
                            onChange={(event) => {
                              const value = event.target.value;
                              if (value === '__custom__') {
                                updatePlayerDraft(draft.key, {
                                  customModel: true,
                                  model: '',
                                });
                              } else {
                                updatePlayerDraft(draft.key, {
                                  customModel: false,
                                  model: value,
                                });
                              }
                            }}
                          >
                            <option value="">Select a model</option>
                            {catalog.map((model) => (
                              <option key={model} value={model}>
                                {model}
                              </option>
                            ))}
                            <option value="__custom__">Custom model ID…</option>
                          </select>
                        )}
                        {custom && (
                          <input
                            value={draft.model}
                            onChange={(event) =>
                              updatePlayerDraft(draft.key, {
                                model: event.target.value,
                                customModel: true,
                              })
                            }
                            placeholder={
                              providerDraft.provider === 'Mock' ? 'mock' : 'type a model ID'
                            }
                          />
                        )}
                      </label>
                      <label className="builder-field">
                        <span>Reasoning effort</span>
                        <select
                          value={draft.reasoning_effort}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, {
                              reasoning_effort: event.target.value,
                            })
                          }
                        >
                          <option value="minimal">minimal</option>
                          <option value="low">low</option>
                          <option value="medium">medium</option>
                          <option value="high">high</option>
                          <option value="none">none</option>
                          <option value="">provider default</option>
                        </select>
                      </label>
                      <label className="builder-field">
                        <span>Temperature</span>
                        <input
                          type="number"
                          step="0.1"
                          value={draft.temperature}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { temperature: event.target.value })
                          }
                        />
                      </label>
                      <label className="builder-field">
                        <span>Max tokens</span>
                        <input
                          type="number"
                          min="1"
                          value={draft.max_tokens}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { max_tokens: event.target.value })
                          }
                          placeholder="optional"
                        />
                      </label>
                      <label className="builder-check">
                        <input
                          type="checkbox"
                          checked={draft.json_mode}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { json_mode: event.target.checked })
                          }
                        />
                        <span>Request JSON mode</span>
                      </label>
                      <label className="builder-check">
                        <input
                          type="checkbox"
                          checked={draft.memory}
                          onChange={(event) =>
                            updatePlayerDraft(draft.key, { memory: event.target.checked })
                          }
                        />
                        <span>Remember its prior games in memory</span>
                      </label>
                      {draft.memory && (
                        <>
                          <label className="builder-field">
                            <span>Memory ID</span>
                            <input
                              value={draft.memory_id}
                              onChange={(event) =>
                                updatePlayerDraft(draft.key, { memory_id: event.target.value })
                              }
                              placeholder={draft.id.trim() || 'same as player ID'}
                            />
                          </label>
                          <label className="builder-field">
                            <span>Memory mode</span>
                            <select
                              value={draft.memory_mode}
                              onChange={(event) =>
                                updatePlayerDraft(draft.key, { memory_mode: event.target.value })
                              }
                            >
                              <option value="both">both (graph + transcript)</option>
                              <option value="graph">graph</option>
                              <option value="transcript">transcript</option>
                              <option value="off">off</option>
                            </select>
                          </label>
                        </>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="builder-head">
              <button className="btn" type="button" onClick={addPlayerDraft}>
                ＋ Add player
              </button>
            </div>
            {playersError && <p className="modal-warn">{playersError}</p>}
            <div className="modal-actions">
              <button className="btn" type="button" onClick={() => setStage(1)}>
                Back
              </button>
              <button
                className="btn primary"
                type="button"
                disabled={savingPlayers}
                onClick={() => void finishPlayers()}
              >
                {savingPlayers ? 'Creating players…' : 'Finish setup'}
              </button>
            </div>
          </div>
        )}

        {stage === 3 && (
          <div className="wizard-body">
            <h2>You&apos;re set up</h2>
            <p className="modal-sub">
              Provider <b>{providerDraft.name || providerDraft.id}</b> is saved and the roster now
              has:
            </p>
            <ul className="wizard-list">
              {createdPlayers.map((player) => (
                <li key={player.id}>
                  <b>{player.name}</b> ({player.id}) · {player.model}
                </li>
              ))}
            </ul>
            <p className="modal-sub">
              You can add more players later from the Setup button, or from the new-game dialog.
            </p>
            <div className="modal-actions">
              <button
                className="btn primary"
                type="button"
                disabled={entering}
                onClick={() => void enterApp()}
              >
                {entering ? 'Opening…' : 'Enter CNA'}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
