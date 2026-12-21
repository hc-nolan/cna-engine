import type { TurningPoint } from '../turning-points';
import { turningPointsUpTo } from '../turning-points';

/**
 * Where the game turned, most consequential first, limited to the weeks the
 * playhead has actually reached: a replay should not spoil a capture or a
 * destruction that has not been watched yet. Clicking a point seeks there.
 */
export default function TurningPoints({
  points,
  turn,
  onSeek,
}: {
  points: TurningPoint[];
  turn: number;
  onSeek?: (turn: number) => void;
}) {
  const visible = points.filter((point) => point.turn <= turn);
  const shown = turningPointsUpTo(points, turn);
  return (
    <div className="panel turning-points">
      <h2>
        Turning points
        <span className="turning-count">
          {visible.length > shown.length ? `top ${shown.length} of ${visible.length}` : ''}
        </span>
      </h2>
      {shown.length === 0 && (
        <div className="empty" style={{ padding: 8 }}>
          Nothing decisive yet.
        </div>
      )}
      <div className="turning-list">
        {shown.map((point) => (
          <button
            key={point.id}
            className={`turning tp-${point.kind}${point.turn === turn ? ' current' : ''}`}
            onClick={() => onSeek?.(point.turn)}
            title={`Week ${point.turn}: ${point.title}`}
          >
            <span className="tp-week">w{point.turn}</span>
            <span className="tp-body">
              <span className="tp-title">{point.title}</span>
              {point.detail && <span className="tp-detail">{point.detail}</span>}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
