import { useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { getJson, listPlayers, messageOf, sendJson, usePolled } from '../data.ts';
import { MEMORY, memoryMode } from '../league.ts';
import Picker from '../Picker';
import { Glyph, PlayerFields, ProviderFields, saveProfile, useModels, usePlayed } from '../PlayerForm';
import { copyOf, draftId, EFFORTS, newPlayerDraft, newProviderDraft, playerPayload, playerProblem, providerDraftFrom, providerProblem, tidy } from '../players.ts';
import type { ProviderDraft } from '../players.ts';
import { PLAYER_FILLS } from '../SetupMap';
import { Notice, SiteHeader } from '../Shell';
import type { PlayerInfo, ProviderProfileInfo } from '../types';

function settingsOf(p: PlayerInfo): [string, string][] {
  const { reasoning_effort: effort = '', temperature, max_tokens: most, json_mode: json } = p.thinking;
  const mode = memoryMode(p.memory?.mode);
  const shared = p.memory && mode !== 'off' && p.memory.player !== p.id ? ` (${p.memory.player})` : '';
  const rows: [string, string][] = [
    ['Model', p.model],
    ['Provider', p.provider_name ?? p.provider_id ?? p.provider ?? 'Unknown'],
    ['Memory', MEMORY[mode].label + shared],
    ['Reasoning', EFFORTS.find((e) => e.value === (effort ?? ''))?.label ?? String(effort)],
    ['Temperature', tidy(temperature)],
  ];
  if (most) rows.push(['Max tokens', most.toLocaleString('en-US')]);
  if (json) rows.push(['JSON mode', 'On']);
  return rows;
}

function PlayerCard({ player, fill, onCopy, onRemoved }: { player: PlayerInfo; fill: string; onCopy?: () => void; onRemoved: () => void }) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const remove = async (): Promise<void> => {
    setBusy(true);
    setError('');
    try {
      await sendJson('DELETE', `/api/players/${encodeURIComponent(player.id)}`);
      onRemoved();
    } catch (e) {
      setError(`Couldn't remove ${player.name}: ${messageOf(e)}`);
      setBusy(false);
    }
  };
  return (
    <li>
      <span className="done-tile" style={{ background: fill }}>
        <Glyph mode={memoryMode(player.memory?.mode)} width={42} stroke={3} />
      </span>
      <div className="player-card">
        <h3>{player.name}</h3>
        <dl>
          {settingsOf(player).map(([term, value]) => (
            <div key={term}>
              <dt>{term}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
        {error && <Notice>{error}</Notice>}
        {asking ? (
          <div className="actions">
            <span>Remove this player? Its past results stay on the leaderboard.</span>
            <button className="quiet" type="button" disabled={busy} onClick={() => void remove()}>Remove</button>
            <button className="quiet" type="button" autoFocus disabled={busy} onClick={() => setAsking(false)}>Keep</button>
          </div>
        ) : (
          <div className="actions">
            {onCopy && <button className="quiet" type="button" aria-label={`Copy ${player.name} to a new player`} onClick={onCopy}>Copy to a new player</button>}
            <button className="quiet" type="button" aria-label={`Remove ${player.name}`} onClick={() => setAsking(true)}>Remove</button>
          </div>
        )}
      </div>
    </li>
  );
}

/** A key can expire, so it can be replaced. The rest of a provider stays as its players were made with it. */
function ReplaceKey({ provider, onSaved }: { provider: ProviderDraft; onSaved: (saved: ProviderProfileInfo) => void }) {
  const [open, setOpen] = useState(false);
  const [key, setKey] = useState('');
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);
  const save = async (): Promise<void> => {
    if (!key.trim() || busy) return;
    setBusy(true);
    setStatus('');
    try {
      onSaved(await saveProfile({ ...provider, api_key: key }));
      setKey('');
      setOpen(false);
      setStatus('API key saved.');
    } catch (e) {
      setStatus(`Couldn't save the key: ${messageOf(e)}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="replace-key">
      {open ? (
        <>
          <div className="setup-fields">
            <label className="wide">
              New API key
              <input
                type="password"
                autoComplete="off"
                autoFocus
                value={key}
                onChange={(e) => setKey(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key !== 'Enter') return;
                  e.preventDefault(); // The form around this adds the player.
                  void save();
                }}
              />
            </label>
          </div>
          <div className="setup-fetch">
            <button className="outlined" type="button" disabled={busy || !key.trim()} onClick={() => void save()}>Save key</button>
            <button className="quiet" type="button" onClick={() => { setOpen(false); setKey(''); setStatus(''); }}>Cancel</button>
          </div>
        </>
      ) : (
        <button className="quiet" type="button" onClick={() => { setOpen(true); setStatus(''); }}>Replace API key</button>
      )}
      <span role="status">{status}</span>
    </div>
  );
}

function AddPlayer({ roster, copied, onAdded }: { roster: PlayerInfo[]; copied: PlayerInfo | null; onAdded: () => void }) {
  const played = usePlayed();
  const [providers, setProviders] = useState<ProviderProfileInfo[] | null>(null);
  const [provider, setProvider] = useState<ProviderDraft>(newProviderDraft);
  const [draft, setDraft] = useState(() => (copied ? copyOf(copied, 0) : newPlayerDraft(0)));
  const [error, setError] = useState('');
  const [added, setAdded] = useState('');
  const [saving, setSaving] = useState(false);
  const models = useModels();
  const { list, status, reset, fetch } = models;
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (!copied) return;
    heading.current?.scrollIntoView({ block: 'start' });
    heading.current?.focus({ preventScroll: true });
  }, [copied]);

  useEffect(() => {
    let cancelled = false;
    getJson<{ providers?: ProviderProfileInfo[] }>('/api/providers').then(
      (body) => {
        if (cancelled) return;
        const all = body.providers ?? [];
        setProviders(all);
        const first = all.find((p) => p.id === copied?.provider_id) ?? all[0];
        if (first) setProvider(providerDraftFrom(first));
      },
      (e) => !cancelled && setError(`Couldn't load the saved providers: ${messageOf(e)}`),
    );
    return () => {
      cancelled = true;
    };
  }, [copied]);

  useEffect(() => {
    if (provider.existing && status === 'idle') void fetch(provider);
  }, [provider, status, fetch]);

  // A provider with one model leaves nothing to choose.
  useEffect(() => {
    if (status === 'ok' && list.length === 1) setDraft((d) => (d.model ? d : { ...d, model: list[0] }));
  }, [status, list]);

  const keepProvider = (saved: ProviderProfileInfo): void => {
    setProviders((all) => [...(all ?? []).filter((p) => p.id !== saved.id), saved]);
    setProvider(providerDraftFrom(saved));
    reset();
  };
  const mock = provider.provider === 'Mock';
  /** The copy itself is draft 0; once it's added, the form is a plain one again. */
  const copying = draft.key === 0 ? copied : null;

  const add = async (event: FormEvent): Promise<void> => {
    event.preventDefault();
    if (saving) return;
    setAdded('');
    const problem = (provider.existing ? '' : providerProblem(provider)) || playerProblem([draft], roster, played, mock)?.[1];
    setError(problem ?? '');
    if (problem) return;
    setSaving(true);
    try {
      if (!provider.existing) keepProvider(await saveProfile(provider));
      await sendJson('POST', '/api/players', playerPayload(draft, provider.id.trim()));
      setAdded(`${draft.name.trim() || draftId(draft)} is ready to play.`);
      setDraft(newPlayerDraft(draft.key + 1));
      onAdded();
    } catch (e) {
      setError(`Couldn't add the player: ${messageOf(e)}`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="setup-form players" noValidate onSubmit={(e) => void add(e)}>
      <div>
        <h2 ref={heading} tabIndex={-1}>{copying ? `Copy ${copying.name}` : 'Add a player'}</h2>
        {copying && <p className="muted">The copy starts with its own memory. Give it a name, then change what you want to compare.</p>}
      </div>
      <div className="setup-fields">
        <Picker
          className="wide"
          label="Provider"
          value={provider.existing ? provider.id : ''}
          choices={[...(providers ?? []).map((p) => ({ value: p.id, label: p.name ? `${p.name} (${p.id})` : p.id })), { value: '', label: 'New provider' }]}
          onChange={(id) => {
            const found = providers?.find((p) => p.id === id);
            setProvider(found ? providerDraftFrom(found) : newProviderDraft());
            reset();
          }}
        />
        {!provider.existing && (
          <ProviderFields
            draft={provider}
            onEdit={(patch, resetModels) => {
              setProvider((p) => ({ ...p, ...patch }));
              if (resetModels) reset();
            }}
          />
        )}
      </div>
      {provider.existing ? (
        !mock && <ReplaceKey key={provider.id} provider={provider} onSaved={keepProvider} />
      ) : (
        <div className="setup-fetch">
          <button className="outlined" type="button" disabled={status === 'loading'} onClick={() => void fetch(provider)}>Fetch models</button>
          {status !== 'error' && <span role="status">{models.text}</span>}
        </div>
      )}
      <PlayerFields key={draft.key} draft={draft} models={models} mock={mock} onEdit={(patch) => setDraft((d) => ({ ...d, ...patch }))} />
      {error && <Notice>{error}</Notice>}
      <div className="setup-actions">
        <button className="go" type="submit" disabled={saving || !providers}>{saving ? 'Adding' : 'Add player'}</button>
        <span role="status">{added}</span>
      </div>
    </form>
  );
}

export default function Players() {
  const { value: roster, error, reload } = usePolled(listPlayers);
  /** Counts up so that copying the same player twice starts the form again. */
  const [copy, setCopy] = useState<{ player: PlayerInfo | null; n: number }>({ player: null, n: 0 });

  return (
    <div className="page">
      <SiteHeader current="players" />
      <div className="columns">
        <section className="roster">
          <h1>Players</h1>
          <p className="muted">A player&apos;s settings never change, so its results stay comparable. To try something different, copy it to a new player.</p>
          {error && <Notice>{error}</Notice>}
          {roster && !roster.length && <p className="empty">No players yet.</p>}
          <ul className="plain-list">
            {(roster ?? []).map((p, i) => (
              <PlayerCard
                key={p.id}
                player={p}
                fill={PLAYER_FILLS[i % PLAYER_FILLS.length]}
                onCopy={p.provider_id ? () => setCopy({ player: p, n: copy.n + 1 }) : undefined}
                onRemoved={reload}
              />
            ))}
          </ul>
        </section>
        <section className="add-player">
          {roster && <AddPlayer key={copy.n} roster={roster} copied={copy.player} onAdded={reload} />}
        </section>
      </div>
    </div>
  );
}
