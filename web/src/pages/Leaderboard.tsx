import { useEffect, useMemo, useRef, useState } from 'react';
import type { PointerEvent } from 'react';
import { getJson, usePolled } from '../data.ts';
import type { ReplayRow } from '../data.ts';
import { IslesView } from '../isles.ts';
import { MEMORY, START_RATING, memoryPhrase, rankPlayers } from '../league.ts';
import type { Standing } from '../league.ts';
import { link } from '../route.ts';
import { Notice, SiteHeader } from '../Shell';
import { money, shortCount, timeText } from '../usage.ts';

const count = (n: number, one: string, many: string): string => `${n} ${n === 1 ? one : many}`;

export function MemoryGlyph({ mode, width }: { mode: string; width: number }) {
  return (
    <svg className="memory-glyph" viewBox="0 0 54 36" width={width} height={Math.round((width * 2) / 3)} fill="none" stroke="currentColor" strokeWidth="3.4" aria-hidden="true">
      <rect x="2" y="2" width="50" height="32" />
      <path d={(MEMORY[mode] ?? MEMORY.off).glyph} />
    </svg>
  );
}

function Isles({ players, selected, onSelect }: { players: Standing[]; selected: string; onSelect: (name: string) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<IslesView | null>(null);
  useEffect(() => {
    const el = canvas.current;
    if (!el) return undefined;
    const v = new IslesView(el);
    v.selected = selected;
    view.current = v;
    const draw = (): void => v.draw(players);
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    if (document.fonts) {
      void Promise.all([document.fonts.load('800 20px Archivo'), document.fonts.load('650 16px Archivo')]).then(draw);
    }
    return () => observer.disconnect();
  }, [players, selected]);
  return (
    <canvas
      ref={canvas}
      className="isles"
      role="img"
      aria-label="Each player's rating as an island. Players above 1500 stand above the sea, players below it are under water. The table below has the same ratings."
      onClick={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        const name = view.current?.pick(e.clientX - box.left, e.clientY - box.top);
        if (name) onSelect(name);
      }}
    />
  );
}

function trend(p: Standing): string {
  const span = Math.min(10, p.games);
  const change = Math.round(p.rating) - Math.round(p.history[p.history.length - 1 - span]);
  const word = change > 0 ? `Up ${change}` : change < 0 ? `Down ${-change}` : 'Level';
  return `${word} over the last ${span === 1 ? 'game' : `${span} games`}.`;
}

function RatingChart({ players, current }: { players: Standing[]; current: Standing }) {
  const [tip, setTip] = useState<number | null>(null);
  const games = Math.max(...players.map((p) => p.games));
  const all = players.flatMap((p) => p.history);
  const spread = Math.max(...all) - Math.min(...all);
  const step = spread > 400 ? 100 : 50;
  const low = Math.floor((Math.min(...all) - 1) / step) * step;
  const high = Math.ceil((Math.max(...all) + 1) / step) * step;
  const x = (n: number): number => 44 + (516 * n) / games;
  const y = (v: number): number => 360 - (350 * (v - low)) / (high - low);
  const path = (p: Standing): string => p.history.map((v, n) => `${n ? 'L' : 'M'}${x(n).toFixed(1)} ${y(v).toFixed(1)}`).join('');
  const grid: number[] = [];
  for (let v = low; v <= high; v += step) grid.push(v);
  const at = tip === null ? null : Math.min(current.games, tip);
  const hover = (e: PointerEvent<SVGSVGElement>): void => {
    const box = e.currentTarget.getBoundingClientRect();
    const n = Math.round(((((e.clientX - box.left) / box.width) * 620 - 44) / 516) * games);
    setTip(n < 0 || n > games ? null : n);
  };
  return (
    <div className="rating-chart">
      <svg
        viewBox="0 0 620 400"
        width="100%"
        role="img"
        aria-label={`${current.name} went from ${START_RATING} to ${Math.round(current.rating)} over ${count(current.games, 'game', 'games')}`}
        onPointerMove={hover}
        onPointerLeave={() => setTip(null)}
      >
        {grid.map((v) => (
          <g key={v}>
            <line x1="44" x2="560" y1={y(v)} y2={y(v)} stroke={v === START_RATING ? '#93a3bd' : '#2a3d5e'} />
            <text x="36" y={y(v) + 5} textAnchor="end" fill="#bfcadb">{v}</text>
          </g>
        ))}
        {[...players.filter((p) => p !== current), current].map((p) => (
          <path key={p.name} d={path(p)} fill="none" stroke={p === current ? '#ffb199' : '#566987'} strokeWidth={p === current ? 3 : 1.5} strokeLinejoin="round" strokeLinecap="round" />
        ))}
        <circle cx={x(current.games)} cy={y(current.rating)} r="5" fill="#ffb199" stroke="#111c30" strokeWidth="2" />
        <text x={x(current.games) + 11} y={y(current.rating) + 5} fill="#fff" fontWeight="700">{Math.round(current.rating)}</text>
        {at !== null && (
          <>
            <line x1={x(at)} x2={x(at)} y1="10" y2="360" stroke="#ced7e4" />
            <circle cx={x(at)} cy={y(current.history[at])} r="5" fill="#fff" stroke="#111c30" strokeWidth="2" />
          </>
        )}
        <text x="44" y="390" fill="#bfcadb">Start</text>
        <text x="560" y="390" textAnchor="end" fill="#bfcadb">Game {games}</text>
      </svg>
      {at !== null && (
        <div className="chart-tip" style={{ left: `${(x(at) / 620) * 100}%` }}>
          <strong>{Math.round(current.history[at])}</strong> {at ? `after game ${at}` : 'at the start'}
        </div>
      )}
    </div>
  );
}

/** What the players cost to run: totals, with the average game under them. */
function UsageTable({ players }: { players: Standing[] }) {
  const counted = players.filter((p) => p.used.games > 0);
  if (!counted.length) return null;
  return (
    <section className="league-usage">
      <h2>What each player used</h2>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th scope="col">Player</th>
              <th scope="col">Games counted</th>
              <th scope="col">Tokens</th>
              <th scope="col">Model calls</th>
              <th scope="col">Time</th>
              <th scope="col">Cost</th>
            </tr>
          </thead>
          <tbody>
            {counted.map(({ name, used }) => {
              const least = used.partial ? 'at least ' : '';
              const about = least || (used.estimated ? 'about ' : '');
              return (
                <tr key={name}>
                  <td><strong>{name}</strong></td>
                  <td>{used.games}</td>
                  <td>{used.tokens ? <>{least}{shortCount(used.tokens)}<span>{shortCount(used.tokens / used.games)} a game</span></> : 'Unknown'}</td>
                  <td>{used.agentTurns.toLocaleString('en-US')}<span>{Math.round(used.agentTurns / used.games)} a game</span></td>
                  <td>{timeText(used.modelMs)}<span>{timeText(used.modelMs / used.games)} a game</span></td>
                  <td>
                    {used.pricedGames ? (
                      <>
                        {about}{money(used.costUsd)}
                        <span>{money(used.costUsd / used.pricedGames)} a game{used.pricedGames < used.games && `, ${used.pricedGames} of ${used.games} games priced`}</span>
                      </>
                    ) : 'Unknown'}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <p className="muted">Time is spent waiting on the model. A cost marked “about” is worked out from the provider's list prices.</p>
    </section>
  );
}

export default function Leaderboard() {
  const { value, error } = usePolled(() => getJson<ReplayRow[]>('/api/replays'), 15000);
  const players = useMemo(() => rankPlayers(value ?? []), [value]);
  const [chosen, setChosen] = useState<string | null>(null);
  const current = players.find((p) => p.name === chosen) ?? players[0];

  if (!current) {
    return (
      <div className="page">
        <SiteHeader current="leaderboard" />
        <div className="page-body">
          <h1>Leaderboard</h1>
          {error ? (
            <Notice>{error}</Notice>
          ) : (
            value && (
              <p className="empty">
                Ratings start once two different players have finished a game. <a href={link.games}>Start one</a>
              </p>
            )
          )}
        </div>
      </div>
    );
  }
  return (
    <div className="page">
      <section className="hero league-hero">
        <Isles players={players} selected={current.name} onSelect={setChosen} />
        <SiteHeader current="leaderboard" />
        <h1>Leaderboard</h1>
        <div className="league-pick" aria-live="polite">
          <div className="league-rating">{Math.round(current.rating)}</div>
          <div className="league-name">{current.name}</div>
          <div className="league-memory">
            <MemoryGlyph mode={current.memory} width={26} />
            {MEMORY[current.memory].label}
          </div>
          <p>
            {count(current.won, 'win', 'wins')}, {count(current.lost, 'loss', 'losses')}, {count(current.drawn, 'draw', 'draws')}. {trend(current)}
          </p>
        </div>
        <p className="sea-level">Sea level is 1500, where every player starts.</p>
      </section>
      <div className="columns league-columns">
        <section className="league-table">
          {error && <Notice>{error}</Notice>}
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th scope="col">Player</th>
                  <th scope="col">Rating</th>
                  <th scope="col">Games</th>
                  <th scope="col">Won</th>
                  <th scope="col">Illegal orders</th>
                </tr>
              </thead>
              <tbody>
                {players.map((p) => (
                  <tr key={p.name}>
                    <td>
                      <button className="player-pick" aria-pressed={p === current} onClick={() => setChosen(p.name)}>
                        <MemoryGlyph mode={p.memory} width={32} />
                        <span>
                          <strong>{p.name}</strong>
                          <span>{MEMORY[p.memory].label}</span>
                        </span>
                      </button>
                    </td>
                    <td><strong>{Math.round(p.rating)}</strong></td>
                    <td>{p.games}</td>
                    <td>{Math.round((p.won / p.games) * 100)}%</td>
                    <td>{Math.round(p.illegal / p.games)} a game</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
        <section className="league-chart">
          <h2>Rating after each game</h2>
          <RatingChart players={players} current={current} />
          <p className="muted">
            Pink is {current.name}, {memoryPhrase(current.memory)}. {players.length > 2 ? 'The others are grey.' : 'The other is grey.'}
          </p>
        </section>
        <UsageTable players={players} />
      </div>
    </div>
  );
}
