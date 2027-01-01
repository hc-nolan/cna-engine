// Turns a game's board and record into one frame per week, so that playing,
// scrubbing and drawing are all just a matter of picking an index.
import type { Event, Hex, Side, TruckAssignment, Unit } from './types';
import { applyEvent, buildStory, placeNames, refusalReason, splitError, supplyReasonText, spread } from './story.ts';
import type { BroadcastUnit, RecordAction, RecordDecision, RecordFile, Scene, Story } from './story.ts';
import { buildTurningPoints } from './turning-points.ts';
import type { TurningPoint } from './turning-points.ts';

export const SIDES: Side[] = ['Axis', 'Allied'];
export const other = (side: Side): Side => (side === 'Axis' ? 'Allied' : 'Axis');

/** Flat-top hex centre in map units, foreshortened the way the relief is drawn. */
export const TILT = 0.68;
export const worldX = (hex: Hex): number => 1.5 * hex.r;
export const worldY = (hex: Hex): number => -Math.sqrt(3) * (hex.q + hex.r / 2) * TILT;

export function hexDistance(a: Hex, b: Hex): number {
  const dq = a.q - b.q;
  const dr = a.r - b.r;
  return (Math.abs(dq) + Math.abs(dr) + Math.abs(dq + dr)) / 2;
}

export interface FrameUnit {
  id: number;
  name: string;
  side: Side;
  kind: string;
  hex: Hex;
  strength: number;
  maxStrength: number;
  /** The week supply was lost, or null while the unit is supplied. */
  cutSince: number | null;
}

export interface Trail {
  unit: number;
  side: Side;
  path: Hex[];
}

export interface Strike {
  side: Side;
  attacker: number;
  defender: number;
  from: Hex;
  to: Hex;
}

export interface Frame {
  week: number;
  units: FrameUnit[];
  /** Who stands on each objective, in the order the board lists them. */
  owners: (Side | null)[];
  held: Record<Side, number>;
  strength: Record<Side, number>;
  cut: Record<Side, number>;
  trails: Trail[];
  strikes: Strike[];
  front: { x: number; y: number };
}

export interface Loss {
  week: number;
  side: Side;
  name: string;
}

export interface Campaign {
  scene: Scene;
  record: RecordFile;
  story: Story;
  horizon: number;
  frames: Frame[];
  points: TurningPoint[];
  losses: Loss[];
  places: Place[];
}

export interface Place {
  hex: Hex;
  name: string;
  objective: boolean;
}

const isCut = (supply: string): boolean => supply.toLowerCase() === 'outofsupply';

function listPlaces(scene: Scene): Place[] {
  const objectives = new Set(scene.objectives.map((h) => `${h.q},${h.r}`));
  return [...placeNames(scene)].map(([key, name]) => {
    const [q, r] = key.split(',').map(Number);
    return { hex: { q, r }, name, objective: objectives.has(key) };
  });
}

/** Hexes between two sides before the ground between them is just empty desert. */
const APART = 10;

/** Between the closest opposing pair, or on its Axis unit when they are far apart. */
function frontOf(units: FrameUnit[], fallback: { x: number; y: number }): { x: number; y: number } {
  let best = Infinity;
  let point = fallback;
  for (const a of units) {
    if (a.side !== 'Axis') continue;
    for (const b of units) {
      if (b.side !== 'Allied') continue;
      const distance = hexDistance(a.hex, b.hex);
      if (distance < best) {
        best = distance;
        const t = distance > APART ? 0 : 0.5;
        point = { x: worldX(a.hex) + (worldX(b.hex) - worldX(a.hex)) * t, y: worldY(a.hex) + (worldY(b.hex) - worldY(a.hex)) * t };
      }
    }
  }
  return point;
}

/** What a still should look at: the units around the one nearest the front. */
export function focusOf(frame: Frame): { x: number; y: number } {
  const away = (u: FrameUnit): number => Math.hypot(worldX(u.hex) - frame.front.x, worldY(u.hex) - frame.front.y);
  const nearest = frame.units.reduce<FrameUnit | null>((best, u) => (!best || away(u) < away(best) ? u : best), null);
  if (!nearest) return frame.front;
  const group = frame.units.filter((u) => hexDistance(u.hex, nearest.hex) <= 6);
  return {
    x: group.reduce((sum, u) => sum + worldX(u.hex), 0) / group.length,
    y: group.reduce((sum, u) => sum + worldY(u.hex), 0) / group.length,
  };
}

function smoothFronts(frames: Frame[]): void {
  const raw = frames.map((frame) => frame.front);
  frames.forEach((frame, i) => {
    const near = raw.slice(Math.max(0, i - 3), i + 4);
    frame.front = {
      x: near.reduce((sum, p) => sum + p.x, 0) / near.length,
      y: near.reduce((sum, p) => sum + p.y, 0) / near.length,
    };
  });
}

const DETAILS: Record<string, string> = {
  'Previously unheld.': 'Nobody held it before.',
  'Previously contested.': 'Both sides had units there.',
};

/** The record's terse titles, put the way the pages say them. */
function phrase(point: TurningPoint): TurningPoint {
  const title = point.title
    .replace(/^Axis (take|lose|pull) /, 'Axis $1s ')
    .replace(/^Allied (take|lose|pull) /, 'Allies $1 ')
    .replace(/ from Axis$/, ' from the Axis')
    .replace(/ from Allied$/, ' from the Allies');
  const detail =
    DETAILS[point.detail] ??
    point.detail.replace(/^Losses (\d+)\/(\d+).*$/, 'The attacker loses $1 strength and the defender $2.');
  return { ...point, title, detail };
}

export function buildCampaign(scene: Scene, record: RecordFile): Campaign {
  const story = buildStory(record, scene);
  const units = new Map<number, BroadcastUnit>();
  for (const unit of scene.units) {
    units.set(unit.id, {
      id: unit.id,
      name: unit.name,
      side: unit.side,
      strength: unit.strength,
      maxStrength: unit.max_strength ?? unit.strength,
      kind: unit.kind,
      hex: unit.hex,
      supply: 'InSupply',
    });
  }

  const byWeek = new Map<number, Event[]>();
  for (const event of record.events ?? []) {
    if (event.turn == null) continue;
    const list = byWeek.get(event.turn);
    if (list) list.push(event);
    else byWeek.set(event.turn, [event]);
  }

  const cutSince = new Map<number, number>();
  const losses: Loss[] = [];
  const frames: Frame[] = [];
  let front = { x: 0, y: 0 };

  const snap = (week: number, trails: Trail[], strikes: Strike[]): void => {
    const placed: FrameUnit[] = [];
    const strength = { Axis: 0, Allied: 0 };
    const cut = { Axis: 0, Allied: 0 };
    for (const unit of units.values()) {
      if (unit.eliminated || !unit.hex) continue;
      if (!isCut(unit.supply)) cutSince.delete(unit.id);
      else if (!cutSince.has(unit.id)) cutSince.set(unit.id, week);
      const since = cutSince.get(unit.id) ?? null;
      strength[unit.side] += unit.strength;
      if (since != null) cut[unit.side] += 1;
      placed.push({
        id: unit.id,
        name: unit.name,
        side: unit.side,
        kind: unit.kind,
        hex: unit.hex,
        strength: unit.strength,
        maxStrength: unit.maxStrength ?? unit.strength,
        cutSince: since,
      });
    }
    const owners = scene.objectives.map((objective): Side | null => {
      const here = new Set(
        placed.filter((u) => u.hex.q === objective.q && u.hex.r === objective.r).map((u) => u.side),
      );
      return here.size === 1 ? [...here][0] : null;
    });
    const held = {
      Axis: owners.filter((o) => o === 'Axis').length,
      Allied: owners.filter((o) => o === 'Allied').length,
    };
    front = frontOf(placed, front);
    frames.push({ week, units: placed, owners, held, strength, cut, trails, strikes, front });
  };

  snap(0, [], []);
  for (const { turn } of story.weeks) {
    const trails = new Map<number, Trail>();
    const strikes: Strike[] = [];
    for (const event of byWeek.get(turn) ?? []) {
      if (event.type === 'attack') {
        const defender = units.get(event.defender!);
        for (const id of event.attackers ?? [event.attacker!]) {
          const attacker = units.get(id);
          if (!attacker?.hex || !defender?.hex) continue;
          strikes.push({
            side: attacker.side,
            attacker: attacker.id,
            defender: defender.id,
            from: attacker.hex,
            to: defender.hex,
          });
        }
      }
      if (event.type === 'elimination') {
        const unit = units.get(event.unit!);
        const side = unit?.side ?? event.side;
        if (side) losses.push({ week: turn, side, name: unit?.name ?? event.name ?? 'A unit' });
      }
      const change = applyEvent(units, event);
      if (change?.from && change.to) {
        const trail = trails.get(change.unit.id);
        if (trail) trail.path.push(change.to);
        else trails.set(change.unit.id, { unit: change.unit.id, side: change.unit.side, path: [change.from, change.to] });
      }
    }
    snap(turn, [...trails.values()], strikes);
  }
  smoothFronts(frames);

  return {
    scene,
    record,
    story,
    horizon: story.horizon,
    frames,
    points: buildTurningPoints(story).map(phrase),
    losses,
    places: listPlaces(scene),
  };
}

const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;

export function weekStory(campaign: Campaign, week: number): { title: string; detail: string; point: TurningPoint | null } {
  const facts = campaign.story.weeks[week - 1];
  if (!facts) return { title: 'The opening positions', detail: 'Both sides are in place.', point: null };
  const point = campaign.points
    .filter((p) => p.turn === week)
    .reduce<TurningPoint | null>((best, p) => (!best || p.weight > best.weight ? p : best), null);
  if (point) return { title: point.title, detail: point.detail, point };
  const moved = { Axis: 0, Allied: 0 };
  for (const trail of campaign.frames[week]?.trails ?? []) moved[trail.side] += 1;
  const total = moved.Axis + moved.Allied;
  const title =
    total === 0
      ? 'No movement'
      : moved.Axis && moved.Allied
        ? `${moved.Allied} Allied and ${moved.Axis} Axis units on the move`
        : `${count(total, moved.Axis ? 'Axis unit' : 'Allied unit')} on the move`;
  const detail = facts.convoy ? `An Axis convoy lands ${count(facts.convoy, 'ton')}.` : 'A quiet week.';
  return { title, detail, point: null };
}

/** The week's most telling moments, spaced out enough to be marked on the timeline. */
export function markedPoints(campaign: Campaign, upTo: number, limit = 10): TurningPoint[] {
  const gap = campaign.horizon / 24;
  const kept: TurningPoint[] = [];
  const ranked = campaign.points
    .filter((p) => p.turn <= upTo && p.kind !== 'refusal' && p.kind !== 'convoy')
    .sort((a, b) => b.weight - a.weight || a.turn - b.turn);
  for (const point of ranked) {
    if (kept.length >= limit) break;
    if (kept.every((k) => Math.abs(k.turn - point.turn) >= gap)) kept.push(point);
  }
  return kept.sort((a, b) => a.turn - b.turn);
}

/**
 * A stepped area of objectives held, in a box `horizon` wide and one high per
 * objective. The Allies fill it from the bottom and the Axis from the top.
 */
export function heldArea(campaign: Campaign, side: Side, upTo: number): string {
  const height = campaign.scene.objectives.length;
  const y = (n: number): number => (side === 'Allied' ? height - n : n);
  const base = y(0);
  let path = `M0 ${base}`;
  const last = Math.min(upTo, campaign.frames.length - 1);
  for (let week = 1; week <= last; week += 1) {
    path += `V${y(campaign.frames[week].held[side])}H${week}`;
  }
  return `${path}V${base}Z`;
}

/** "Tobruk", "near Tobruk", or the hex itself when nothing named is close. */
export function whereabouts(campaign: Campaign, hex: Hex): string {
  let best: Place | null = null;
  let distance = Infinity;
  for (const place of campaign.places) {
    const d = hexDistance(place.hex, hex);
    if (d < distance) {
      distance = d;
      best = place;
    }
  }
  if (best && distance === 0) return best.name;
  if (best && distance <= 6) return `near ${best.name}`;
  return `hex ${hex.q}, ${hex.r}`;
}

export interface OrderRow {
  side: Side;
  unit: number | null;
  text: string;
  refused: string | null;
}

function orderText(campaign: Campaign, action: RecordAction, names: Map<number, string>): string | null {
  const id = action.unit ?? action.attacker ?? action.squadron;
  const name = id != null ? names.get(id) ?? `Unit ${id}` : null;
  const target =
    typeof action.target === 'number'
      ? names.get(action.target) ?? `unit ${action.target}`
      : action.target
        ? whereabouts(campaign, action.target)
        : null;
  switch (action.type) {
    case 'move': {
      const end = action.path?.[action.path.length - 1];
      return end ? `${name} moves to ${whereabouts(campaign, end)}` : `${name} moves`;
    }
    case 'attack':
      return `${name} attacks ${target ?? 'the enemy'}`;
    case 'allocateLosses':
      return `Losses taken: ${(action.losses ?? []).map((l) => `${l.toe} from ${names.get(l.unit) ?? `unit ${l.unit}`}`).join(', ')}`;
    case 'plan':
      return action.goal ? `${name} heads for ${whereabouts(campaign, action.goal)}` : null;
    case 'supplyOrder': {
      const priority = (action.units ?? []).map((id) => names.get(id) ?? `unit ${id}`);
      return priority.length
        ? `Supply order: ${priority.join(' → ')}`
        : 'Cleared the supply order (all units go short)';
    }
    case 'truckOrder': {
      const assignments = action.assignments ?? [];
      const parts = describeTruckOrder(
        assignments,
        (id) => names.get(id) ?? `unit ${id}`,
        (route) => depotNameOf(campaign, route),
      );
      return parts
        ? `Truck order: ${parts}`
        : 'Cleared the truck order (no trucks assigned)';
    }
    case 'declareInitiative':
      return `Uses the initiative to move ${action.moveFirst === false ? 'last' : 'first'}`;
    case 'convoyOrder':
      return `Loads coming convoys with ${action.ammoPercent ?? 0}% ammo, ${action.fuelPercent ?? 0}% fuel and ${action.storesPercent ?? 0}% stores`;
    case 'buildDump':
      return `${name ?? 'A unit'} builds a forward supply dump`;
    case 'stockDump': {
      const from = action.from ? whereabouts(campaign, action.from) : 'a depot';
      const to = action.to ? whereabouts(campaign, action.to) : 'a forward dump';
      return `Stocks the forward dump at ${to}: ${action.points ?? 0} ${action.resource ?? 'stores'} points from ${from}`;
    }
    case 'airRecon':
      return `${name} scouts ${target ?? 'ahead'}`;
    case 'bomb':
      return `${name} bombs ${target ?? 'the enemy'}`;
    case 'pass':
    case 'endTurn':
    case 'forceEndTurn':
    case undefined:
      return null;
    default:
      return `${name ?? 'A unit'}: ${action.type.replace(/([A-Z])/g, ' $1').toLowerCase()}`;
  }
}

export function weekOrders(campaign: Campaign, week: number): OrderRow[] {
  const names = new Map<number, string>();
  for (const w of [week - 1, week]) for (const u of campaign.frames[w]?.units ?? []) names.set(u.id, u.name);
  const rows: OrderRow[] = [];
  for (const decision of campaign.record.decisions ?? []) {
    if (decision.turn !== week || !decision.side) continue;
    const add = (action: RecordAction | undefined, refused: string | null): void => {
      const text = action && orderText(campaign, action, names);
      if (!text) return;
      rows.push({ side: decision.side!, unit: action.unit ?? action.attacker ?? action.squadron ?? null, text, refused });
    };
    for (const action of (decision.accepted ?? []).flatMap(spread)) add(action, null);
    for (const r of decision.rejected ?? []) {
      for (const action of spread(r.action)) add(action, refusalReason(r.code ?? splitError(r.error).code));
    }
  }
  return rows;
}

export function depotNameOf(campaign: Campaign, route: Hex): string {
  const depot = campaign.scene.depots.find(
    (d) => d.hex.q === route.q && d.hex.r === route.r,
  );
  return depot?.name ?? `hex ${route.q},${route.r}`;
}

export function describeTruckOrder(
  assignments: TruckAssignment[],
  nameOf: (id: number) => string,
  depotName: (route: Hex) => string,
): string {
  return assignments
    .map((assignment) => {
      const trucks = `${assignment.points} ${assignment.points === 1 ? 'truck' : 'trucks'}`;
      if (assignment.unit != null) return `${nameOf(assignment.unit)} (${trucks})`;
      if (assignment.route) return `route from ${depotName(assignment.route)} (${trucks})`;
      return `unassigned (${trucks})`;
    })
    .join(', ');
}

export interface ShortageRow {
  name: string;
  reason: string;
  demand: number;
  strengthLost: number;
}

export interface DumpLossRow {
  name: string;
  /** Supply points of every commodity together. */
  stock: number;
  by: Side | null;
}

export interface Upkeep {
  pasta: string[];
  evaporation: { subject: string; amount: number }[];
  cut: string[];
  shortages: ShortageRow[];
  /** Units whose supply was delivered by spending a truck point this week. */
  trucked: string[];
  /** Forward supply dumps overrun by the enemy this week. */
  dumpLosses: DumpLossRow[];
  convoy: number;
}

export function weekUpkeep(campaign: Campaign, week: number): Upkeep {
  const events = (campaign.record.events ?? []).filter((e) => e.turn === week);
  const shortages = new Map<string, ShortageRow>();
  const trucked: string[] = [];
  const keyOf = (event: { unit?: number; name?: string }): string =>
    event.unit != null ? `unit:${event.unit}` : `name:${event.name ?? '?'}`;
  for (const event of events) {
    if (event.type === 'supply' && event.by_truck) {
      trucked.push(event.name ?? `unit ${event.unit}`);
    }
    if (event.type === 'supply' && String(event.status ?? '').toLowerCase() === 'outofsupply') {
      shortages.set(keyOf(event), {
        name: event.name ?? 'A unit',
        reason: supplyReasonText(event.reason),
        demand: event.demand ?? 0,
        strengthLost: 0,
      });
    } else if (event.type === 'supplyCost') {
      const key = keyOf(event);
      const row = shortages.get(key) ?? {
        name: event.name ?? 'A unit',
        reason: 'no supply',
        demand: 0,
        strengthLost: 0,
      };
      row.strengthLost = event.strength_lost ?? 0;
      shortages.set(key, row);
    }
  }
  return {
    pasta: events.filter((e) => e.type === 'pasta').map((e) => e.name ?? 'An Italian unit'),
    evaporation: events
      .filter((e) => e.type === 'evaporation')
      .map((e) => ({ subject: e.subject ?? 'Stores', amount: e.amount ?? 0 })),
    cut: (campaign.frames[week]?.units ?? []).filter((u) => u.cutSince != null).map((u) => u.name),
    shortages: [...shortages.values()],
    trucked,
    dumpLosses: events
      .filter((e) => e.type === 'dumpLost' && e.hex)
      .map((e) => ({
        name: whereabouts(campaign, e.hex!),
        stock: typeof e.stock === 'object'
          ? e.stock.ammo + e.stock.fuel + e.stock.stores + e.stock.water
          : e.stock ?? 0,
        by: e.by ?? null,
      })),
    convoy: events.filter((e) => e.type === 'convoy').reduce((sum, e) => sum + (e.tons ?? 0), 0),
  };
}

export interface SideTotals {
  objectives: number;
  strength: number;
  lost: number;
  attacks: number;
  weeksCut: number;
  illegal: number;
  pasta: number;
}

export function sideTotals(campaign: Campaign, side: Side): SideTotals {
  const last = campaign.frames[campaign.frames.length - 1];
  const sideOf = new Map<number, Side>();
  for (const frame of campaign.frames) for (const u of frame.units) sideOf.set(u.id, u.side);
  return {
    objectives: last.held[side],
    strength: last.strength[side],
    lost: campaign.losses.filter((l) => l.side === side).length,
    attacks: campaign.frames.reduce((sum, f) => sum + f.strikes.filter((s) => s.side === side).length, 0),
    weeksCut: campaign.frames.filter((f) => f.week > 0 && f.cut[side] > 0).length,
    illegal: campaign.story.weeks.reduce((sum, w) => sum + w.sides[side].refusals, 0),
    pasta: (campaign.record.events ?? []).filter((e) => e.type === 'pasta' && sideOf.get(e.unit!) === side).length,
  };
}

/** How the game ended, in a few words. An elimination win can score 0 to 0. */
export function resultText(winner: Side | null, reason: string | undefined, winnerScore: number, loserScore: number): string {
  if (!winner) return `drew ${winnerScore} to ${loserScore}`;
  if (reason === 'Elimination') return 'wins by elimination';
  if (reason === 'Automatic') return 'wins outright';
  // Conditions are met or not; the scores behind them are grades, not a tally.
  if (reason === 'Conditions') return 'wins on the victory conditions';
  return `wins ${Math.max(winnerScore, loserScore)} to ${Math.min(winnerScore, loserScore)}`;
}

export type LiveUnits = Map<number, Map<number, Unit>>;
export type { RecordDecision };
