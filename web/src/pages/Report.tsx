import { useEffect, useState } from 'react';
import type { AnalysisResponse, SeatUsage, Side } from '../types';
import { SIDES, heldArea, markedPoints, resultText, sideTotals } from '../campaign.ts';
import type { Campaign, SideTotals } from '../campaign.ts';
import { getJson, messageOf, usePolled, useReplay } from '../data.ts';
import type { ReplayRow } from '../data.ts';
import { link } from '../route.ts';
import { MapStill, Notice } from '../Shell';
import { costText, timeText, tokenText } from '../usage.ts';

const ROWS: { label: string; key: keyof SideTotals }[] = [
  { label: 'Objectives', key: 'objectives' },
  { label: 'Strength left', key: 'strength' },
  { label: 'Units lost', key: 'lost' },
  { label: 'Attacks', key: 'attacks' },
  { label: 'Weeks with a unit cut off', key: 'weeksCut' },
  { label: 'Illegal orders', key: 'illegal' },
  { label: 'Extra water for pasta', key: 'pasta' },
];

const USAGE_ROWS: { label: string; text: (u: SeatUsage) => string }[] = [
  { label: 'Tokens', text: tokenText },
  { label: 'Model calls', text: (u) => String(u.agentTurns) },
  { label: 'Time waiting on the model', text: (u) => timeText(u.modelMs) },
  { label: 'Cost', text: costText },
];

const sideClass = (side: Side): string => (side === 'Axis' ? 'axis-text' : 'allied-text');

/** Who led, in words, for people who cannot see the chart. */
function leadText(campaign: Campaign): string {
  const spans: string[] = [];
  let lead = '';
  for (const frame of campaign.frames.slice(1)) {
    const { Axis, Allied } = frame.held;
    const now = Axis === Allied ? 'The sides are level' : Axis > Allied ? 'The Axis leads' : 'The Allies lead';
    if (now !== lead) spans.push(`${now} from week ${frame.week}.`);
    lead = now;
  }
  return spans.join(' ');
}

function HeldChart({ campaign }: { campaign: Campaign }) {
  const last = campaign.frames.length - 1;
  return (
    <section className="report-chart">
      <h2>Objectives held, week by week</h2>
      <div className="table-scroll" tabIndex={0} role="region" aria-label="Objectives held, week by week">
        <div className="chart-width">
          <div className="chart-marks">
            {markedPoints(campaign, last, 9).map((p, i) => (
              <div
                key={p.id}
                className={p.turn > last * 0.86 ? 'late' : undefined}
                style={{ left: `${((p.turn - 0.5) / last) * 100}%`, top: (i % 3) * 26 }}
              >
                <span>{p.title}</span>
              </div>
            ))}
          </div>
          <svg
            viewBox={`0 0 ${last} ${campaign.scene.objectives.length}`}
            preserveAspectRatio="none"
            role="img"
            aria-label={leadText(campaign)}
          >
            <path d={heldArea(campaign, 'Axis', last)} fill="var(--axis)" />
            <path d={heldArea(campaign, 'Allied', last)} fill="var(--allied)" />
          </svg>
          <div className="chart-ends">
            <span>Week 1</span>
            <span>Week {last}</span>
          </div>
        </div>
      </div>
    </section>
  );
}

/** The narrator is a model call, so it only runs when asked. */
function HowTheyPlayed({ file }: { file: string }) {
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    setText('');
    setError('');
  }, [file]);
  const write = async (): Promise<void> => {
    setBusy(true);
    setError('');
    try {
      const { narrative } = await getJson<AnalysisResponse>(`/api/analyze/${encodeURIComponent(file)}`);
      if (narrative.trim()) setText(narrative);
      else setError('The narrator returned nothing. Try again.');
    } catch (reason) {
      setError(messageOf(reason));
    }
    setBusy(false);
  };
  return (
    <section className="report-story">
      <h2>How they played</h2>
      {text ? (
        text.split(/\n\s*\n/).map((paragraph, i) => <p key={i}>{paragraph}</p>)
      ) : (
        <>
          <p className="muted">The narrator model can read the record and describe how each side played.</p>
          {error && <Notice>{error}</Notice>}
          <button className="go" disabled={busy} onClick={() => void write()}>
            {busy ? 'Reading the record' : 'Describe this game'}
          </button>
        </>
      )}
    </section>
  );
}

export default function Report({ file }: { file: string }) {
  const { campaign, names, error } = useReplay(file);
  const rows = usePolled(() => getJson<ReplayRow[]>('/api/replays'));
  const row = rows.value?.find((r) => r.file === file) ?? null;
  const last = campaign ? campaign.frames.length - 1 : 0;
  const totals = campaign && { Axis: sideTotals(campaign, 'Axis'), Allied: sideTotals(campaign, 'Allied') };
  const winner = row?.winner ?? campaign?.record.winner ?? null;
  const key = campaign && markedPoints(campaign, last, 1)[0];

  let headline = '';
  if (row) {
    headline = resultText(winner, row.reason, winner === 'Allied' ? row.allied_score : row.axis_score, winner === 'Allied' ? row.axis_score : row.allied_score);
  }
  return (
    <div className="page">
      <section className="hero report-hero">
        <MapStill
          campaign={campaign}
          week={last}
          label={`Final positions, week ${last}`}
          framing={(width, narrow) => ({ cx: narrow ? 0.33 : 0.63, cy: narrow ? 0.26 : 0.47, z: narrow ? 3.25 : width / 225, at: { x: 62, y: -68 } })}
        />
        <div className="hero-shade" />
        <header className="back-header">
          <a className="quiet" href={link.games}>Games</a>
        </header>
        <div className="hero-text">
          {error && <Notice>{error}</Notice>}
          {campaign && (
            <>
              <h1>
                {winner ? (
                  <>
                    <span className={sideClass(winner)}>{names[winner]}</span>
                    <br />
                    {headline || 'wins'}
                  </>
                ) : (
                  <>
                    <span className="axis-text">{names.Axis}</span> and <span className="allied-text">{names.Allied}</span>
                    <br />
                    {headline ? headline.replace('drew', 'draw') : 'draw'}
                  </>
                )}
              </h1>
              <p>
                {key ? `Turning point, week ${key.turn}: ${/^(Axis|Allies) /.test(key.title) ? 'the ' : ''}${key.title}.` : `The game ran for ${last} weeks.`}
              </p>
              <a className="go" href={link.replay(file)}>Watch replay</a>
            </>
          )}
        </div>
      </section>
      {campaign && totals && last > 0 && (
        <>
          <HeldChart campaign={campaign} />
          <div className="columns report-columns">
            <section className="report-stats">
              <table>
                <thead>
                  <tr>
                    <td />
                    {SIDES.map((side) => (
                      <th key={side} scope="col" className={sideClass(side)}>
                        {names[side]}
                        <br />
                        {side}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {ROWS.map(({ label, key: k }) => (
                    <tr key={k}>
                      <th scope="row">{label}</th>
                      <td>{totals.Axis[k]}</td>
                      <td>{totals.Allied[k]}</td>
                    </tr>
                  ))}
                  {(row?.axis.usage || row?.allied.usage) &&
                    USAGE_ROWS.map(({ label, text }) => (
                      <tr key={label}>
                        <th scope="row">{label}</th>
                        {[row.axis.usage, row.allied.usage].map((u, i) => <td key={i}>{u?.agentTurns ? text(u) : 'None'}</td>)}
                      </tr>
                    ))}
                </tbody>
              </table>
            </section>
            <HowTheyPlayed file={file} />
          </div>
          <section className="report-losses">
            <h2>Units lost</h2>
            <div>
              {SIDES.map((side) => {
                const lost = campaign.losses.filter((l) => l.side === side);
                return (
                  <div key={side}>
                    <h3 className={sideClass(side)}>{side}</h3>
                    <p>{lost.length ? lost.map((l, i) => `${l.name} (${i ? '' : 'week '}${l.week})`).join(', ') : 'None'}</p>
                  </div>
                );
              })}
            </div>
          </section>
        </>
      )}
    </div>
  );
}
