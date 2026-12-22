import { useEffect, useState } from 'react';
import type { PlayerInfo, Side } from '../types';
import type { Campaign } from '../campaign.ts';
import { resultText, whereabouts } from '../campaign.ts';
import { getJson, listPlayers, messageOf, sendJson, useLiveGame, useOpening, usePolled, useReplay } from '../data.ts';
import type { GameRow, ReplayRow } from '../data.ts';
import Picker from '../Picker';
import { go, link } from '../route.ts';
import { MapStill, Notice, SiteHeader } from '../Shell';

export function scoreText(row: ReplayRow): string {
  if (row.reason === 'Elimination') return 'Elimination';
  if (row.reason === 'Automatic') return 'Automatic';
  if (row.reason === 'Conditions') return 'Conditions';
  const score = `${row.axis_score} to ${row.allied_score}`;
  return row.winner ? score : `${score}, draw`;
}

function standing(campaign: Campaign): string {
  const frame = campaign.frames[campaign.frames.length - 1];
  const { Axis, Allied } = frame.held;
  const lead = Axis === Allied
    ? `The sides are level at ${Axis} each`
    : Axis > Allied
      ? `The Axis leads ${Axis} to ${Allied}`
      : `The Allies lead ${Allied} to ${Axis}`;
  const strike = frame.strikes[frame.strikes.length - 1];
  if (!strike) return `${lead}.`;
  const place = whereabouts(campaign, strike.to);
  const where = place.startsWith('near') ? place : `at ${place}`;
  const leader: Side | null = Axis === Allied ? null : Axis > Allied ? 'Axis' : 'Allied';
  if (leader === strike.side) return `${lead} and ${leader === 'Axis' ? 'is' : 'are'} attacking ${where}.`;
  return `${lead}. The ${strike.side === 'Axis' ? 'Axis is' : 'Allies are'} attacking ${where}.`;
}

function Hero({ live, last }: { live: GameRow | null; last: ReplayRow | null }) {
  const playing = useLiveGame(live?.id ?? null);
  const replay = useReplay(live ? null : last?.file ?? null);
  const opening = useOpening();
  const source = live ? playing : replay;
  const campaign = source.campaign;
  const week = campaign ? campaign.frames.length - 1 : 0;
  const axis = live?.axis ?? last?.axis.name;
  const allied = live?.allied ?? last?.allied.name;

  return (
    <section className="hero games-hero">
      <MapStill
        campaign={campaign ?? opening}
        week={week}
        label={live ? 'Where the armies are now' : 'Where the armies are'}
        framing={(width, narrow) => ({ cx: narrow ? 0.55 : 0.75, cy: narrow ? 0.32 : 0.58, z: narrow ? 14 : Math.max(16, width / 72) })}
      />
      <div className="hero-shade" />
      <SiteHeader current="games" />
      <div className="hero-text">
        {axis && allied ? (
          <>
            <div className="hero-kicker">
              {live
                ? `${live.running ? 'Playing now' : 'Paused'}, week ${Math.max(1, week)} of ${campaign?.horizon ?? 111}`
                : `Last game, ${last!.turns} weeks`}
            </div>
            <h1>
              <span className="axis-text">{axis}</span>
              <br />
              <span className="allied-text">{allied}</span>
            </h1>
            <p>
              {live
                ? campaign ? standing(campaign) : 'Loading the map.'
                : last!.winner
                  ? `The ${last!.winner === 'Axis' ? 'Axis' : 'Allied side'} ${resultText(last!.winner, last!.reason, last!.axis_score, last!.allied_score)}.`
                  : `A draw, ${last!.axis_score} to ${last!.allied_score}.`}
            </p>
            <a className="go" href={live ? link.live(live.id) : link.replay(last!.file)}>
              {live ? 'Watch' : 'Watch replay'}
            </a>
          </>
        ) : (
          <>
            <h1>No games yet</h1>
            <p>Choose who plays each side to start the first one.</p>
          </>
        )}
      </div>
    </section>
  );
}

function NewGame({ players }: { players: PlayerInfo[] }) {
  const [axis, setAxis] = useState('');
  const [allied, setAllied] = useState('');
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    if (!players.length) return;
    const known = (id: string): boolean => players.some((p) => p.id === id);
    setAxis((id) => (known(id) ? id : players[0].id));
    setAllied((id) => (known(id) ? id : (players[1] ?? players[0]).id));
  }, [players]);

  const start = async (): Promise<void> => {
    setStarting(true);
    setError('');
    try {
      const { id } = await sendJson<{ id: number }>('POST', '/api/games', { allied, axis });
      // A new game waits at its first week until it is told to play.
      await sendJson('POST', `/api/games/${id}/play`);
      go(link.live(id));
    } catch (reason) {
      setError(messageOf(reason));
      setStarting(false);
    }
  };

  const choices = players.map((p) => ({ value: p.id, label: p.name }));
  return (
    <section className="new-game">
      <h2>New game</h2>
      <div className="stack">
        <Picker className="field axis-text" label="Axis" value={axis} choices={choices} onChange={setAxis} />
        <Picker className="field allied-text" label="Allied" value={allied} choices={choices} onChange={setAllied} />
        {error && <Notice>{error}</Notice>}
        <div className="actions">
          <button className="go" disabled={starting || !axis || !allied} onClick={() => void start()}>
            {starting ? 'Starting' : 'Start game'}
          </button>
          <button
            className="quiet"
            onClick={() => {
              setAxis(allied);
              setAllied(axis);
            }}
          >
            Swap sides
          </button>
        </div>
      </div>
    </section>
  );
}

export default function Games() {
  const games = usePolled(() => getJson<GameRow[]>('/api/games'), 4000);
  const replays = usePolled(() => getJson<ReplayRow[]>('/api/replays'), 15000);
  const players = usePolled(listPlayers);
  const open = (games.value ?? []).filter((g) => !g.finished).sort((a, b) => b.id - a.id);
  const live = open.find((g) => g.running) ?? open[0] ?? null;
  const others = open.filter((g) => g !== live);
  const finished = [...(replays.value ?? [])].reverse();
  const error = games.error || replays.error || players.error;
  const name = (row: ReplayRow, side: Side) => {
    const seat = side === 'Axis' ? row.axis : row.allied;
    return row.winner === side ? <strong>{seat.name}</strong> : seat.name;
  };

  return (
    <div className="page">
      <Hero live={live} last={games.value ? finished[0] ?? null : null} />
      <div className="columns">
        <section className="games-list">
          {error && <Notice>{error}</Notice>}
          {others.length > 0 && (
            <>
              <h2>Also playing</h2>
              <ul className="plain-list also">
                {others.map((g) => (
                  <li key={g.id}>
                    <a href={link.live(g.id)}>{g.axis} against {g.allied}</a>
                    <span>{g.running ? `Week ${Math.max(1, g.turn)}` : `Paused in week ${Math.max(1, g.turn)}`}</span>
                  </li>
                ))}
              </ul>
            </>
          )}
          <h2>Finished games</h2>
          {replays.value && finished.length === 0 ? (
            <p className="muted">Games appear here once they end.</p>
          ) : (
            <div className="table-scroll" tabIndex={0} role="region" aria-label="Finished games">
              <table className="games-table">
                <thead>
                  <tr>
                    <th scope="col">Axis</th>
                    <th scope="col">Allied</th>
                    <th scope="col">Score</th>
                    <th scope="col">Weeks</th>
                    <th scope="col"><span className="sr-only">Open</span></th>
                  </tr>
                </thead>
                <tbody>
                  {finished.map((row) => (
                    <tr key={row.file}>
                      <td>{name(row, 'Axis')}</td>
                      <td>{name(row, 'Allied')}</td>
                      <td>{scoreText(row)}</td>
                      <td>{row.turns}</td>
                      <td className="row-links">
                        <a href={link.report(row.file)}>Report</a>
                        <a href={link.replay(row.file)}>Replay</a>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
        <NewGame players={players.value ?? []} />
      </div>
    </div>
  );
}
