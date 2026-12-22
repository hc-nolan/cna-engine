import { useCallback, useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { getJson, listPlayers, messageOf, sendJson, usePolled } from './data.ts';
import { memoryMode } from './league.ts';
import Picker from './Picker';
import { Glyph, PlayerFields, ProviderFields, runsOn, saveProfile, useModels, usePlayed } from './PlayerForm';
import { draftId, newPlayerDraft, newProviderDraft, playerPayload, playerProblem, providerDraftFrom, providerProblem } from './players.ts';
import type { PlayerDraft, ProviderDraft } from './players.ts';
import { go, link } from './route.ts';
import SetupMap, { PLAYER_FILLS } from './SetupMap';
import { Notice } from './Shell';
import type { ProviderProfileInfo } from './types';

const STEPS = ['Intro', 'Provider', 'Players', 'Done'];

export default function SetupWizard() {
  const { value: roster, error: rosterError, reload: reloadRoster } = usePolled(listPlayers);
  const played = usePlayed();
  const [stage, setStage] = useState(0);
  const [seen, setSeen] = useState(0);
  const [providers, setProviders] = useState<ProviderProfileInfo[]>([]);
  const [providerDraft, setProviderDraft] = useState<ProviderDraft>(newProviderDraft);
  const [providerError, setProviderError] = useState('');
  const [savingProvider, setSavingProvider] = useState(false);
  const models = useModels();
  const { list: catalog, status: catalogStatus, reset: resetCatalog, fetch: fetchCatalog } = models;
  const [drafts, setDrafts] = useState<PlayerDraft[]>([]);
  /** A draft's key, or a saved player's ID. */
  const [selected, setSelected] = useState<number | string | null>(null);
  const [playersError, setPlayersError] = useState('');
  const [savingPlayers, setSavingPlayers] = useState(false);
  const nextKey = useRef(1);
  const heading = useRef<HTMLHeadingElement>(null);

  const saved = roster ?? [];
  const draft = drafts.find((d) => d.key === selected) ?? (saved.some((p) => p.id === selected) ? undefined : drafts[0]);
  const savedPlayer = draft ? undefined : (saved.find((p) => p.id === selected) ?? saved[0]);
  const isMock = providerDraft.provider === 'Mock';

  const show = (next: number): void => {
    setStage(next);
    setSeen((most) => Math.max(most, next));
  };

  // A new step starts at its heading, for the page and for a screen reader.
  const shownStage = useRef(stage);
  useEffect(() => {
    if (shownStage.current === stage) return;
    shownStage.current = stage;
    window.scrollTo(0, 0);
    heading.current?.focus({ preventScroll: true });
  }, [stage]);

  useEffect(() => {
    let cancelled = false;
    getJson<{ providers?: ProviderProfileInfo[] }>('/api/providers').then(
      (data) => {
        if (cancelled) return;
        const list = data.providers ?? [];
        setProviders(list);
        if (list.length > 0) setProviderDraft(providerDraftFrom(list[0]));
      },
      () => !cancelled && setProviderError("Couldn't load the saved provider profiles."),
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const editProvider = (patch: Partial<ProviderDraft>, resetModels = false): void => {
    setProviderDraft((current) => ({ ...current, ...patch }));
    if (resetModels) resetCatalog();
  };

  useEffect(() => {
    if (stage === 2 && catalogStatus === 'idle') void fetchCatalog(providerDraft);
  }, [stage, catalogStatus, fetchCatalog, providerDraft]);

  useEffect(() => {
    if (stage !== 2 || catalogStatus !== 'ok' || catalog.length !== 1) return;
    setDrafts((list) => list.map((d) => (d.model ? d : { ...d, model: catalog[0] })));
  }, [stage, catalogStatus, catalog]);

  const selectProvider = (value: string): void => {
    setProviderError('');
    resetCatalog();
    const profile = providers.find((item) => item.id === value);
    setProviderDraft(profile ? providerDraftFrom(profile) : newProviderDraft());
  };

  const saveProvider = async (event?: FormEvent): Promise<void> => {
    event?.preventDefault();
    if (savingProvider) return;
    setProviderError('');
    const problem = providerProblem(providerDraft);
    if (problem) {
      setProviderError(problem);
      return;
    }
    setSavingProvider(true);
    try {
      const provider = await saveProfile(providerDraft);
      setProviders((list) =>
        list.some((p) => p.id === provider.id) ? list.map((p) => (p.id === provider.id ? provider : p)) : [...list, provider],
      );
      setProviderDraft(providerDraftFrom(provider));
      setPlayersError('');
      show(2);
    } catch (e) {
      setProviderError(`Couldn't save the provider: ${messageOf(e)}`);
    } finally {
      setSavingProvider(false);
    }
  };

  const addDraft = useCallback(() => {
    const key = nextKey.current;
    nextKey.current += 1;
    setDrafts((list) => {
      const taken = new Set([...(roster ?? []).flatMap((p) => [p.id, p.name]), ...list.flatMap((d) => [draftId(d), d.name.trim()]), ...played]);
      let n = (roster?.length ?? 0) + list.length + 1;
      while (taken.has(`player-${n}`) || taken.has(`Player ${n}`)) n += 1;
      return [...list, newPlayerDraft(key, { name: `Player ${n}`, model: catalog.length === 1 ? catalog[0] : '' })];
    });
    setSelected(key);
  }, [roster, catalog, played]);

  // With nobody saved yet, the step opens on a first player to fill in.
  useEffect(() => {
    if (stage === 2 && roster?.length === 0 && drafts.length === 0) addDraft();
  }, [stage, roster, drafts.length, addDraft]);

  const editDraft = (patch: Partial<PlayerDraft>): void =>
    setDrafts((list) => list.map((d) => (d === draft ? { ...d, ...patch } : d)));

  const savePlayers = async (): Promise<void> => {
    setPlayersError('');
    if (!drafts.length) {
      show(3);
      return;
    }
    const problem = playerProblem(drafts, saved, played, isMock);
    if (problem) {
      setSelected(problem[0].key);
      setPlayersError(problem[1]);
      return;
    }
    setSavingPlayers(true);
    for (const d of drafts) {
      try {
        await sendJson('POST', '/api/players', playerPayload(d, providerDraft.id.trim()));
      } catch (e) {
        setPlayersError(`Couldn't save ${d.name.trim() || draftId(d)}: ${messageOf(e)}`);
        setSelected(d.key);
        setSavingPlayers(false);
        reloadRoster();
        return;
      }
      // Saved ones leave the drafts, so trying again never makes them twice.
      setDrafts((list) => list.filter((x) => x.key !== d.key));
    }
    setSavingPlayers(false);
    setSelected(null);
    reloadRoster();
    show(3);
  };

  const remove = async (): Promise<void> => {
    setPlayersError('');
    if (draft) {
      setDrafts((list) => list.filter((d) => d !== draft));
    } else if (savedPlayer) {
      try {
        await sendJson('DELETE', `/api/players/${encodeURIComponent(savedPlayer.id)}`);
        reloadRoster();
      } catch (e) {
        setPlayersError(`Couldn't remove ${savedPlayer.name}: ${messageOf(e)}`);
        return;
      }
    }
    setSelected(null);
  };

  /** The step links save on the way forward, just as the buttons do. */
  const jump = (to: number): void => {
    if (to === stage || savingProvider || savingPlayers) return;
    if (to > stage && stage === 1) void saveProvider();
    else if (to > stage && stage === 2) void savePlayers();
    else if (to === 2 && !providerDraft.existing) show(1);
    else show(to);
  };

  const counters = [...saved.map((p) => memoryMode(p.memory?.mode)), ...drafts.map((d) => d.memory_mode)];
  const tiles = [
    ...saved.map((p) => ({ key: p.id as string | number, name: p.name, mode: memoryMode(p.memory?.mode), on: p === savedPlayer })),
    ...drafts.map((d) => ({ key: d.key as string | number, name: d.name.trim() || draftId(d) || 'New player', mode: d.memory_mode, on: d === draft })),
  ];

  return (
    <div className="setup">
      <SetupMap step={stage} counters={counters} />
      <div className="setup-shade" />
      <header className="setup-head">
        <nav aria-label="Setup steps">
          {STEPS.map((label, i) => (
            <button key={label} type="button" disabled={i > seen} aria-current={i === stage ? 'step' : undefined} onClick={() => jump(i)}>
              {label}
            </button>
          ))}
        </nav>
        {stage < 3 && (
          <button className="quiet" type="button" onClick={() => go(link.games)}>
            Skip setup
          </button>
        )}
      </header>

      <main className="setup-body">
        {stage === 0 && (
          <div className="setup-intro">
            <h1 ref={heading} tabIndex={-1}>
              Campaign for
              <br />
              North Africa
            </h1>
            <p className="setup-lead">
              A 1978 wargame so detailed that Italian units need extra water to cook their pasta. Here, language models have to play it.
            </p>
            <div className="setup-about">
              <p>
                <a href="https://en.wikipedia.org/wiki/The_Campaign_for_North_Africa" target="_blank" rel="noreferrer">The original</a> takes
                thousands of hours and was built as a simulation, not a balanced game. So it tests whether a model can reason about a messy,
                interdependent system.
              </p>
              <p>
                Build players that persist between games, choose what kind of memory they get, and rank them in tournaments. We want to know
                two things: can anyone get good at this game, and does memory help?
              </p>
            </div>
            <div className="setup-actions">
              <button className="go" type="button" onClick={() => show(1)}>Get started</button>
              <span className="setup-credit">
                Forked from{' '}
                <a href="https://github.com/JacksonAHannan/cna-ai-benchmark" target="_blank" rel="noreferrer">JacksonAHannan/cna-ai-benchmark</a>
              </span>
            </div>
          </div>
        )}

        {stage === 1 && (
          <form className="setup-form" noValidate onSubmit={(e) => void saveProvider(e)}>
            <div>
              <h1 ref={heading} tabIndex={-1}>Connect a provider</h1>
              <p className="muted">The service that runs your players&apos; models.</p>
            </div>
            <div className="setup-fields">
              {providers.length > 0 && (
                <Picker
                  className="wide"
                  label="Saved profile"
                  value={providerDraft.existing ? providerDraft.id : ''}
                  choices={[
                    { value: '', label: 'New provider profile' },
                    ...providers.map((p) => ({ value: p.id, label: p.name ? `${p.name} (${p.id})` : p.id })),
                  ]}
                  onChange={selectProvider}
                />
              )}
              <ProviderFields draft={providerDraft} onEdit={editProvider} />
            </div>
            <div className="setup-fetch">
              <button className="outlined" type="button" disabled={catalogStatus === 'loading'} onClick={() => void fetchCatalog(providerDraft)}>
                Fetch models
              </button>
              <span role="status">{models.text}</span>
            </div>
            {providerError && <Notice>{providerError}</Notice>}
            <div className="setup-actions">
              <button className="go" type="submit" disabled={savingProvider}>{savingProvider ? 'Saving' : 'Continue to players'}</button>
              <button className="quiet" type="button" onClick={() => show(0)}>Back</button>
            </div>
          </form>
        )}

        {stage === 2 && (
          <div className="setup-form players">
            <div>
              <h1 ref={heading} tabIndex={-1}>Build your players</h1>
              <p className="muted">Each one can play either side.</p>
            </div>
            <div className="player-tiles">
              {tiles.map((t, i) => (
                <button
                  key={t.key}
                  type="button"
                  aria-pressed={t.on}
                  aria-label={typeof t.key === 'number' ? `Edit ${t.name}` : `Show ${t.name}`}
                  style={{ background: PLAYER_FILLS[i % PLAYER_FILLS.length] }}
                  onClick={() => setSelected(t.key)}
                >
                  <Glyph mode={t.mode} width={58} stroke={2.6} />
                  <span>{t.name}</span>
                </button>
              ))}
              <button className="add" type="button" onClick={addDraft}>Add player</button>
            </div>

            {savedPlayer && (
              <div>
                <strong className="saved-name">{savedPlayer.name}</strong>
                <p className="muted">{runsOn(savedPlayer)}</p>
                <p className="muted">Saved players can&apos;t be edited, so their results stay comparable. Add another player to try other settings.</p>
              </div>
            )}

            {draft && <PlayerFields key={draft.key} draft={draft} models={models} mock={isMock} onEdit={editDraft} />}

            {(playersError || rosterError) && <Notice>{playersError || rosterError}</Notice>}
            <div className="setup-actions">
              <button className="go" type="button" disabled={savingPlayers || !roster} onClick={() => void savePlayers()}>
                {savingPlayers ? 'Saving' : 'Finish setup'}
              </button>
              <button className="quiet" type="button" onClick={() => show(1)}>Back</button>
              {(savedPlayer || tiles.length > 1) && (
                <button className="quiet" type="button" disabled={savingPlayers} onClick={() => void remove()}>
                  Remove this player
                </button>
              )}
            </div>
          </div>
        )}

        {stage === 3 && (
          <div className="setup-done">
            <h1 ref={heading} tabIndex={-1}>You&apos;re set up</h1>
            <ul className="plain-list">
              {saved.map((p, i) => (
                <li key={p.id}>
                  <span className="done-tile" style={{ background: PLAYER_FILLS[i % PLAYER_FILLS.length] }}>
                    <Glyph mode={memoryMode(p.memory?.mode)} width={42} stroke={3} />
                  </span>
                  <span>
                    <strong>{p.name}</strong>
                    <span className="muted">{runsOn(p)}</span>
                  </span>
                </li>
              ))}
            </ul>
            <div className="setup-actions">
              <a className="go" href={link.games}>Enter CNA</a>
              <button className="quiet" type="button" onClick={() => show(2)}>Add more players</button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
