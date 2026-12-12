import type { Commentator } from '../commentary';

/**
 * The commentary: one paragraph per week, written from the week's numbers by
 * `createCommentator`. Deterministic on purpose — a viewer can check any sentence
 * against the log, and no model answers while the replay runs.
 *
 * Clicking a week seeks there, so the panel doubles as the timetable it describes.
 */
export default function Commentary({
  commentator,
  turn,
  onSeek,
}: {
  commentator: Commentator | null;
  turn: number;
  onSeek?: (turn: number) => void;
}) {
  if (!commentator) {
    return (
      <div className="panel commentary">
        <h2>Commentary</h2>
        <div className="empty" style={{ padding: 8 }}>
          Written from a finished record — pick a replay.
        </div>
      </div>
    );
  }
  const current = commentator.forWeek(turn);
  // The last few weeks, newest first: enough to see the run of play without
  // turning the panel into the log again.
  const recent = commentator.weeks.filter((week) => week.turn <= turn).slice(-4).reverse();
  return (
    <div className="panel commentary">
      <h2>
        Commentary
        <span className="commentary-where">
          {current ? `week ${current.turn}` : ''}
        </span>
      </h2>
      {current && (
        <div className="commentary-now">
          <p className="commentary-headline">{current.headline}</p>
          <ul>
            {current.lines.map((line, i) => (
              <li key={i}>{line}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="commentary-past">
        {recent.slice(1).map((week) => (
          <button
            key={week.turn}
            className="commentary-week"
            onClick={() => onSeek?.(week.turn)}
            title={`Week ${week.turn}: ${week.headline}`}
          >
            <span className="wk">w{week.turn}</span>
            <span className="headline">{week.headline}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
