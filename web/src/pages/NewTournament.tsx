import { useState } from 'react';
import { listPlayers, messageOf, sendJson, usePolled } from '../data.ts';
import type { TournamentInfo } from '../data.ts';
import { MEMORY, memoryMode } from '../league.ts';
import { go, link } from '../route.ts';
import { Notice, SiteHeader } from '../Shell';
import { MemoryGlyph } from './Leaderboard';

/** The server's rule for one game per pair: sides alternate, so nobody is always Axis. */
const oneSided = (axis: number, allied: number): boolean => axis < allied === ((axis + allied) % 2 === 1);

function Choice({ legend, name, value, options, onChange }: {
  legend: string;
  name: string;
  value: boolean;
  options: [string, string];
  onChange: (value: boolean) => void;
}) {
  return (
    <fieldset>
      <legend>{legend}</legend>
      <div className="options tight">
        {options.map((label, i) => (
          <label className="opt" key={label}>
            <input type="radio" name={name} checked={value === (i === 0)} onChange={() => onChange(i === 0)} />
            {label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export default function NewTournament() {
  const { value: roster, error } = usePolled(listPlayers);
  const [dropped, setDropped] = useState<string[]>([]);
  const [bothSides, setBothSides] = useState(true);
  const [keepMemory, setKeepMemory] = useState(true);
  const [starting, setStarting] = useState(false);
  const [failure, setFailure] = useState('');

  const everyone = roster ?? [];
  const picked = everyone.filter((p) => !dropped.includes(p.id));
  const n = picked.length;
  const games = n < 2 ? 0 : (n * (n - 1)) / (bothSides ? 1 : 2);
  const each = bothSides ? 2 * (n - 1) : n - 1;

  const start = async (): Promise<void> => {
    setStarting(true);
    setFailure('');
    try {
      const t = await sendJson<TournamentInfo>('POST', '/api/tournaments', {
        players: picked.map((p) => p.id),
        both_sides: bothSides,
        keep_memory: keepMemory,
      });
      go(link.tournament(t.id));
    } catch (e) {
      setFailure(messageOf(e));
      setStarting(false);
    }
  };

  return (
    <div className="page">
      <SiteHeader current="tournaments" />
      <div className="columns new-cup">
        <section className="new-cup-form">
          <h1>New tournament</h1>
          {error && <Notice>{error}</Notice>}
          <div>
            <div className="picker-head">
              <h2>Players</h2>
              {everyone.length > 0 && (
                <button className="quiet" onClick={() => setDropped(n === everyone.length ? everyone.map((p) => p.id) : [])}>
                  {n === everyone.length ? 'Clear all' : 'Pick all'}
                </button>
              )}
            </div>
            {roster && !everyone.length && (
              <p>There are no players yet. <a href={link.players}>Add some</a></p>
            )}
            <div className="picker">
              {everyone.map((p) => {
                const on = !dropped.includes(p.id);
                const mode = memoryMode(p.memory?.mode);
                return (
                  <button key={p.id} aria-pressed={on} onClick={() => setDropped(on ? [...dropped, p.id] : dropped.filter((d) => d !== p.id))}>
                    <MemoryGlyph mode={mode} width={36} />
                    <span className="picker-name">
                      <strong>{p.name}</strong>
                      <span>{MEMORY[mode].label}</span>
                    </span>
                    <span className="tick">
                      {on && (
                        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" fill="none" stroke="#16203a" strokeWidth="2.6">
                          <path d="M3 8.5L6.5 12L13 4.5" />
                        </svg>
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
          <Choice legend="Sides" name="sides" value={bothSides} options={['Each pair plays both sides', 'One game per pair']} onChange={setBothSides} />
          <Choice legend="Memory from earlier games" name="memory" value={keepMemory} options={['Players keep it', 'Everyone starts empty']} onChange={setKeepMemory} />
        </section>
        <section className="new-cup-size">
          <div aria-live="polite">
            <div className="cup-count">{games}</div>
            <div className="cup-each">{games === 1 ? 'game' : games ? `games, ${each} for each player` : 'games'}</div>
          </div>
          <div className="cup-grid" aria-hidden="true" style={{ gridTemplateColumns: `repeat(${Math.max(1, n)}, minmax(0, 1fr))` }}>
            {picked.flatMap((a, i) =>
              picked.map((b, j) => <span key={`${a.id} ${b.id}`} className={i !== j && (bothSides || oneSided(i, j)) ? 'on' : ''} />),
            )}
          </div>
          <div className="stack">
            {failure && <Notice>{failure}</Notice>}
            {n > 1 ? (
              <div>
                <button className="go" disabled={starting} onClick={() => void start()}>
                  {starting ? 'Starting' : 'Start tournament'}
                </button>
              </div>
            ) : (
              <p>Pick at least 2 players.</p>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
