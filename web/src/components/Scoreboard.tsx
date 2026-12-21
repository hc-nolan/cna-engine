import type { Side } from '../types';
import type { Week } from '../story';

/**
 * The board, as a broadcaster would put it on screen: objectives held of the
 * nine on the map, strength, how many units are in supply — both sides, with the
 * week between them. Every number is read off the record's own cut of the game
 * (`buildStory`), so it cannot disagree with the commentary beside it.
 */
export default function Scoreboard({
  week,
  horizon,
  objectives,
  names,
}: {
  week: Week | null;
  horizon: number;
  /** Objective names, from the map: the dots below are these, in order. */
  objectives: string[];
  names: { allied: string; axis: string };
}) {
  if (!week) return null;
  const total = Math.max(1, objectives.length);
  return (
    <div className="scoreboard">
      <SideBoard
        side="Allied"
        title={names.allied}
        objectives={objectives}
        control={week.objectives}
        numbers={week.sides.Allied}
      />
      <div className="scoreboard-week">
        <span>
          week <b>{week.turn}</b> of {horizon}
        </span>
      </div>
      <SideBoard
        side="Axis"
        title={names.axis}
        objectives={objectives}
        control={week.objectives}
        numbers={week.sides.Axis}
        reversed
      />
      <div className="scoreboard-total" title="objectives on the map">
        {total}
      </div>
    </div>
  );
}

function SideBoard({
  side,
  title,
  objectives,
  control,
  numbers,
  reversed,
}: {
  side: Side;
  title: string;
  objectives: string[];
  control: Week['objectives'];
  numbers: Week['sides'][Side];
  reversed?: boolean;
}) {
  const held = side === 'Allied' ? control.Allied : control.Axis;
  const lost = side === 'Allied' ? control.Axis : control.Allied;
  return (
    <div className={`scoreboard-side ${side.toLowerCase()}${reversed ? ' reversed' : ''}`}>
      <div className="scoreboard-line">
        <span className="scoreboard-name">{title}</span>
        <span className="scoreboard-held" title={`${held.length} of ${objectives.length} objectives held`}>
          {held.length}/{objectives.length}
        </span>
      </div>
      {/* Stats on their own line: a long seat name and a long sentence on one row
          means the name is the thing that gets cut. */}
      <div className="scoreboard-stats">
        {numbers.strength} strength · {numbers.inSupply}/{numbers.units} in supply ·{' '}
        {numbers.units} {numbers.units === 1 ? 'unit' : 'units'}
        {numbers.outOfSupply > 0 && <span className="warn"> · {numbers.outOfSupply} cut off</span>}
      </div>
      {/* One dot per objective on the map, filled by whoever stands on it. A hex
          both sides stand on is drawn split rather than awarded: the engine picks
          a winner by hash-map order, which is not information. */}
      <div className="scoreboard-dots" aria-hidden>
        {objectives.map((name) => {
          const isHeld = held.includes(name);
          const isLost = lost.includes(name);
          const isContested = control.contested.includes(name);
          const className = isContested ? 'dot contested' : isHeld ? 'dot held' : isLost ? 'dot lost' : 'dot';
          return <span key={name} className={className} title={`${name}: ${isContested ? 'contested' : isHeld ? 'held' : isLost ? 'enemy' : 'unheld'}`} />;
        })}
      </div>
    </div>
  );
}
