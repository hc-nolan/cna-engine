import { useState } from 'react';
import { getJson, messageOf, sendJson, usePolled } from '../data.ts';
import type { TournamentGame, TournamentInfo } from '../data.ts';
import { MEMORY, memoryMode, memoryPhrase } from '../league.ts';
import { link } from '../route.ts';
import { Notice, SiteHeader } from '../Shell';
import { MemoryGlyph } from './Leaderboard';

type Entrant = TournamentInfo['players'][number];

const HORIZON = 111;
const fullName = (p: Entrant): string => `${p.name}, ${memoryPhrase(memoryMode(p.memory))}`;
const wins = (g: TournamentGame): string => (g.winner ? `${g.winner} won` : 'Drawn');
// A side can win by wiping the other out with the objectives level, so the
// score alone would read as a draw.
const outright = (g: TournamentGame): boolean => g.winner !== null && g.axis_score === g.allied_score;

function cellText(g: TournamentGame): string {
  if (g.status === 'live') return `wk ${g.turns}`;
  if (g.status === 'failed') return 'Failed';
  if (g.status === 'next') return '';
  return outright(g) ? 'Won' : `${g.axis_score}–${g.allied_score}`;
}

function statusText(g: TournamentGame): string {
  if (g.status === 'live') return `Playing now, week ${g.turns} of ${HORIZON}`;
  if (g.status === 'failed') return `Stopped by an error${g.error ? `: ${g.error}` : ''}`;
  if (g.status === 'next') return 'Not played yet';
  const score = outright(g) ? ' outright' : `${g.winner ? ' ' : ', '}${g.axis_score} to ${g.allied_score}`;
  return `${wins(g)}${score} after ${g.turns} weeks`;
}

interface Points {
  player: Entrant;
  points: number;
  played: number;
}

function standings(t: TournamentInfo): Points[] {
  const table = t.players.map((player) => ({ player, points: 0, played: 0 }));
  for (const g of t.games) {
    if (g.status !== 'done') continue;
    const axis = g.winner === 'Axis' ? 1 : g.winner === 'Allied' ? 0 : 0.5;
    table[g.axis].points += axis;
    table[g.axis].played += 1;
    table[g.allied].points += 1 - axis;
    table[g.allied].played += 1;
  }
  return table.sort((a, b) => b.points - a.points || a.played - b.played);
}

function progress(t: TournamentInfo): string {
  const of = (status: TournamentGame['status']): number => t.games.filter((g) => g.status === status).length;
  const parts = [`${of('done')} of ${t.games.length} games played`];
  if (of('live')) parts.push(`${of('live')} playing now`);
  if (of('failed')) parts.push(`${of('failed')} failed`);
  if (t.stopping) parts.push('stopping after these');
  else if (!t.running && !t.finished) parts.push('stopped');
  return parts.join(', ');
}

function Matrix({ t, selected, onSelect }: { t: TournamentInfo; selected: TournamentGame; onSelect: (g: TournamentGame) => void }) {
  return (
    <div className="matrix-scroll">
      <table className="matrix" aria-label="Results, Axis score first">
        <thead>
          <tr>
            <th scope="col">
              <span className="axis-text">Axis down the side</span>
              <br />
              <span className="allied-text">Allied across the top</span>
            </th>
            {t.players.map((p) => (
              <th key={p.id} scope="col" aria-label={fullName(p)}>
                <span>
                  <MemoryGlyph mode={memoryMode(p.memory)} width={34} />
                  <span className="matrix-name">{p.name}</span>
                </span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {t.players.map((p, axis) => (
            <tr key={p.id}>
              <th scope="row" aria-label={fullName(p)}>
                <span>
                  <MemoryGlyph mode={memoryMode(p.memory)} width={34} />
                  <span className="matrix-name">{p.name}</span>
                </span>
              </th>
              {t.players.map((q, allied) => {
                const g = t.games.find((game) => game.axis === axis && game.allied === allied);
                if (!g) return <td key={q.id} />;
                const tone = g.status === 'done' ? (g.winner ?? 'draw').toLowerCase() : g.status;
                return (
                  <td key={q.id}>
                    <button
                      className={`cell ${tone}`}
                      aria-pressed={g === selected}
                      aria-label={`${fullName(p)} as Axis against ${fullName(q)} as Allied: ${statusText(g)}`}
                      onClick={() => onSelect(g)}
                    >
                      {cellText(g)}
                    </button>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function SelectedGame({ t, g }: { t: TournamentInfo; g: TournamentGame }) {
  const href = g.status === 'live' && g.game_id !== null ? link.live(g.game_id) : g.status === 'done' && g.file ? link.report(g.file) : null;
  return (
    <div className="picked-game" aria-live="polite">
      <div className="muted">{statusText(g)}</div>
      {([['axis-text', t.players[g.axis]], ['allied-text', t.players[g.allied]]] as const).map(([tone, p]) => (
        <div key={tone}>
          <div className={`picked-name ${tone}`}>{p.name}</div>
          <div className="picked-memory">
            <MemoryGlyph mode={memoryMode(p.memory)} width={24} />
            {MEMORY[memoryMode(p.memory)].label}
          </div>
        </div>
      ))}
      {href && (
        <a className="go" href={href}>
          {g.status === 'live' ? 'Watch' : 'Match report'}
        </a>
      )}
    </div>
  );
}

function PastTournaments({ list }: { list: TournamentInfo[] }) {
  return (
    <section className="past">
      <h2>{list.every((t) => t.finished) ? 'Past tournaments' : 'Other tournaments'}</h2>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th scope="col">Tournament</th>
              <th scope="col">Winner</th>
              <th scope="col">Points</th>
              <th scope="col">Games</th>
            </tr>
          </thead>
          <tbody>
            {list.map((t) => {
              const [first, second] = standings(t);
              const shared = second && second.points === first.points;
              return (
                <tr key={t.id}>
                  <td><a href={link.tournament(t.id)}>{t.name}</a></td>
                  <td>{!t.finished ? 'Not finished' : shared ? 'Shared' : fullName(first.player)}</td>
                  <td>{first.points} of {first.played}</td>
                  <td>{t.games.length}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
}

export default function Tournament({ id }: { id: string | null }) {
  const { value: all, error, reload } = usePolled(() => getJson<TournamentInfo[]>('/api/tournaments'), 3000);
  const [chosen, setChosen] = useState<string | null>(null);
  const [failure, setFailure] = useState('');
  const [busy, setBusy] = useState(false);
  const t = id ? all?.find((x) => String(x.id) === id) : all?.[all.length - 1];

  if (!t) {
    return (
      <div className="page">
        <SiteHeader current="tournaments" />
        <div className="page-body">
          <h1>Tournaments</h1>
          {error && <Notice>{error}</Notice>}
          {all && (
            <>
              <p className="empty">{id ? 'There is no tournament here.' : 'Every player meets every other. None have been played yet.'}</p>
              <p className="empty"><a className="go" href={link.newTournament}>New tournament</a></p>
            </>
          )}
        </div>
      </div>
    );
  }

  const keyOf = (g: TournamentGame): string => `${t.id}:${g.axis}:${g.allied}`;
  const selected =
    t.games.find((g) => keyOf(g) === chosen) ??
    t.games.find((g) => g.status === 'live') ??
    [...t.games].reverse().find((g) => g.status === 'done') ??
    t.games[0];
  const done = t.games.filter((g) => g.status === 'done');
  const tally = (winner: TournamentGame['winner']): number => done.filter((g) => g.winner === winner).length;
  const others = (all ?? []).filter((x) => x !== t).reverse();
  const act = async (verb: 'stop' | 'resume'): Promise<void> => {
    setBusy(true);
    setFailure('');
    try {
      await sendJson('POST', `/api/tournaments/${t.id}/${verb}`);
      reload();
    } catch (e) {
      setFailure(messageOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page">
      <SiteHeader current="tournaments" />
      <section className="cup-head">
        <div>
          <h1>{t.name}</h1>
          <p>{progress(t)}</p>
        </div>
        <div className="actions">
          {t.running && !t.stopping && (
            <button className="quiet" disabled={busy} onClick={() => void act('stop')}>
              Stop after these games
            </button>
          )}
          {!t.running && !t.finished && (
            <button className="quiet" disabled={busy} onClick={() => void act('resume')}>
              Resume
            </button>
          )}
          <a className="go" href={link.newTournament}>New tournament</a>
        </div>
      </section>
      {(failure || error) && <div className="cup-notice"><Notice>{failure || error}</Notice></div>}
      <div className="columns cup-columns">
        <section className="cup-results">
          <Matrix t={t} selected={selected} onSelect={(g) => setChosen(keyOf(g))} />
          <div className="tally">
            <span><i className="axis" />Axis won {tally('Axis')}</span>
            <span><i className="allied" />Allied won {tally('Allied')}</span>
            <span><i className="draw" />Drawn {tally(null)}</span>
            <span><i className="live" />Playing now</span>
          </div>
        </section>
        <aside className="cup-side">
          <SelectedGame t={t} g={selected} />
          <h2>Standings</h2>
          <ol className="plain-list standings">
            {standings(t).map(({ player, points, played }) => (
              <li key={player.id}>
                <MemoryGlyph mode={memoryMode(player.memory)} width={26} />
                <span>{player.name}</span>
                <strong>{points}</strong>
                <span>of {played}</span>
              </li>
            ))}
          </ol>
          <p className="fine">A win is 1 point, a draw is a half.</p>
        </aside>
      </div>
      {others.length > 0 && <PastTournaments list={others} />}
    </div>
  );
}
