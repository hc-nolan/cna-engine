import type { Side } from '../types';
import type { SideWeek, Week } from '../story';
import { weeksUpTo } from '../story.ts';

/**
 * Per-side form, one sparkline per week for the counts a viewer reads at a
 * glance: moves, attacks, refusals, declared plans and passes. A model that
 * shuffles, one that has gone passive and one that churns plans make different
 * shapes here, where a stats table would make three identical columns.
 */

const METRICS = [
  { key: 'moves', label: 'moves' },
  { key: 'attacks', label: 'attacks' },
  { key: 'refusals', label: 'refusals' },
  { key: 'plans', label: 'plans' },
  { key: 'passes', label: 'passes' },
] as const;

type MetricKey = (typeof METRICS)[number]['key'];

const WIDTH = 96;
const HEIGHT = 18;

export default function FormStrips({ weeks, turn }: { weeks: Week[]; turn: number }) {
  // Only weeks the playhead has reached: bar heights, tooltips and the current
  // marker must not reveal the rest of the game.
  const visible = weeksUpTo(weeks, turn);
  if (visible.length === 0) return null;
  return (
    <div className="form-strips" aria-label="Form by week">
      {(['Allied', 'Axis'] as Side[]).map((side) => (
        <div key={side} className={`form-side ${side.toLowerCase()}`}>
          <span className="form-side-name">{side}</span>
          {METRICS.map((metric) => (
            <Strip key={metric.key} weeks={visible} side={side} metric={metric.key} label={metric.label} turn={turn} />
          ))}
        </div>
      ))}
    </div>
  );
}

function Strip({
  weeks,
  side,
  metric,
  label,
  turn,
}: {
  weeks: Week[];
  side: Side;
  metric: MetricKey;
  label: string;
  turn: number;
}) {
  const values = weeks.map((week) => Number(week.sides[side][metric as keyof SideWeek]) || 0);
  const max = Math.max(1, ...values);
  const index = Math.min(values.length - 1, Math.max(0, (turn || 1) - 1));
  const current = values[index] ?? 0;
  const bar = WIDTH / values.length;
  const width = bar > 2 ? bar - 1 : Math.max(bar, 0.4);
  const summary = values.map((value, i) => `w${weeks[i].turn}: ${value}`).join(', ');
  return (
    <div className={`strip${current === 0 ? ' quiet' : ''}`} title={`${label} — ${summary}`}>
      <span className="strip-label">{label}</span>
      <svg
        className="strip-bars"
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        aria-hidden
      >
        {values.map((value, i) => {
          const height = value === 0 ? 0 : Math.max(1.5, (value / max) * (HEIGHT - 2));
          return (
            <rect
              key={i}
              className={i === index ? 'current' : undefined}
              x={i * bar}
              y={HEIGHT - height}
              width={width}
              height={height}
            />
          );
        })}
      </svg>
      <span className="strip-now">{current}</span>
    </div>
  );
}
