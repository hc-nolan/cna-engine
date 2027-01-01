// Everything the broadcast can say about one record, derived once.
//
// The rule this file keeps: a number on the screen is a number the record holds.
// Positions come from the engine's own move events, supply from its supply
// events, orders from the decisions the players actually submitted — so any
// sentence the commentary writes can be checked against the log. Nothing here
// invents a plan the players never declared: their *intent* is the destination of
// the last order they gave a unit, which is the only standing goal the record
// carries.
//
// The record arrives from `GET /api/replay/:file`; the board (map, objectives,
// depots, starting units, horizon) arrives from the replay's snapshot. The two
// are joined per week, so the scoreboard and the commentary are the same cut of
// the same game the map is drawing.

import { emptyStock } from './types.ts';
import type { DepotView, Event, GameMap, Hex, Resource, Side, SupplyStock, TruckAssignment, Unit } from './types';

/** The engine's error codes, in the words a viewer needs. */
export const REFUSAL_REASONS: Record<string, string> = {
  // The engine raises InvalidTarget for three different mistakes (hex occupied,
  // attacking your own unit, attacking with an air unit), so the sentence says
  // what is true of all three and lets the engine's own detail say the rest.
  InvalidTarget: 'the target was not a valid one',
  Blocked: 'the unit was boxed in by units or terrain',
  NotControlled: 'the unit was not under that player’s control',
  ZoneOfControl: 'an enemy zone of control barred the way',
  MustAttack: 'an enemy in contact had not been attacked',
  ImpassableHex: 'the route crosses impassable ground',
  NotEnoughMovement: 'it did not have the movement points',
  NotAirUnit: 'that unit is not an air unit',
  EliminatedUnit: 'that unit had already been destroyed',
  PathDiscontinuous: 'the path was not a continuous route',
  UnknownUnit: 'that unit does not exist',
  OutOfSupply: 'the unit was out of supply',
  OutOfWater: 'the unit had no water',
  OutOfFuel: 'the unit was out of fuel',
  OutOfAmmo: 'the unit had no ammunition',
  NotYourUnit: 'that unit belongs to the other side',
  NotYourTurn: 'it was not that side’s turn',
  UnseenUnit: 'the unit was not visible',
  UnseenTarget: 'the target was not visible',
  GameOver: 'the game was already over',
  UnknownHex: 'that hex is not on the map',
  EmptyPath: 'the order named no destination',
  NotAdjacent: 'the target was not adjacent',
  NotInRange: 'the target was out of range',
  NoMissions: 'the squadron had no missions left',
  AlreadyAttacked: 'that unit had already attacked',
  Halted: 'that unit was too far from the enemy to move again',
  CannotRetreat: 'it had nowhere to retreat to',
  Engaged: 'the unit was engaged',
  InvalidAssignment: 'that truck assignment was not valid',
  InvalidDump: 'that forward dump order was not valid',
};

/**
 * `InvalidTarget: hex is occupied` → code, plus the engine's own detail.
 *
 * The record also carries the code on its own (`RejectedAction::code`), which is
 * authoritative; `error` is the string the player was shown.
 */
export function splitError(error: unknown): { code: string; detail: string } {
  const text = String(error ?? '');
  const at = text.indexOf(':');
  if (at < 0) return { code: text.trim() || 'Refused', detail: '' };
  return { code: text.slice(0, at).trim(), detail: text.slice(at + 1).trim() };
}

/** "the target hex is already occupied", for a refusal code. */
export function refusalReason(code: string | null | undefined): string {
  return REFUSAL_REASONS[String(code ?? '')] ?? 'the rules refused it';
}

// ---- the record, as much as the broadcast reads ---------------------------

export interface RecordAction {
  type?: string;
  /** `plan`: a standing intent the engine stores (`SetPlan`). */
  goal?: Hex;
  note?: string | null;
  unit?: number;
  /** `supplyOrder`: the standing priority list, highest first. */
  units?: number[];
  /** `truckOrder`: standing points assigned to formations or depot routes. */
  assignments?: TruckAssignment[];
  /** `convoyOrder`: share of Axis convoy tonnage loaded with each commodity. */
  ammoPercent?: number;
  fuelPercent?: number;
  storesPercent?: number;
  /** `declareInitiative`: whether the holder moves first. */
  moveFirst?: boolean;
  /** `stockDump`: source depot, target dump and points moved of one commodity. */
  resource?: Resource;
  from?: Hex;
  to?: Hex;
  points?: number;
  attacker?: number;
  /** A unit id for `attack`, a hex for `airRecon`/`bomb`. */
  target?: number | Hex;
  squadron?: number;
  path?: Hex[];
  /** `assault`: each enemy hex and who attacks it. */
  assaults?: { hex: Hex; attackers: { unit: number; toe?: number }[] }[];
  /** `allocateLosses`: TOE given up by each unit. */
  losses?: { unit: number; toe: number }[];
}

/** The engine's reasons a unit went short, in the words a viewer needs. */
export const SUPPLY_REASONS: Record<string, string> = {
  noOrder: 'no supply order',
  noStock: 'no stock',
  noTrucks: 'no trucks',
  outOfReach: 'out of reach',
  noFuel: 'not enough fuel delivered',
};

export const supplyReasonText = (reason: unknown): string =>
  SUPPLY_REASONS[String(reason ?? '')] ?? 'no supply';

export interface RejectedAction {
  action?: RecordAction;
  error?: string;
  code?: string;
}

export interface RecordDecision {
  turn?: number;
  side?: Side;
  accepted?: RecordAction[];
  rejected?: RejectedAction[];
  ended_turn?: boolean;
  implicit?: boolean;
  forced?: boolean;
  /** Why the model gave no plan, when it gave none. */
  model_error?: string;
}

export interface RecordFile {
  cancelled?: boolean;
  turns?: number;
  horizon?: number;
  winner?: Side | null;
  decisions?: RecordDecision[];
  events?: Event[];
}

/** What a replay's snapshot says about the board: the map, who holds what, and
 *  the units the game opened with. */
export interface Scene {
  scenario?: string;
  map: GameMap | null;
  objectives: Hex[];
  depots: DepotView[];
  units: Unit[];
  horizon: number;
}

// ---- places: what a viewer calls a hex ------------------------------------

const hexKey = (h: Hex | null | undefined): string | null => (h ? `${h.q},${h.r}` : null);

/** Objective, depot and named-hex labels, so a goal reads as `→ Tobruk`. */
export function placeNames(scene: Scene | null | undefined): Map<string, string> {
  const names = new Map<string, string>();
  for (const cell of scene?.map?.hexes ?? []) {
    if (cell.name) names.set(hexKey(cell.hex)!, cell.name);
  }
  for (const depot of scene?.depots ?? []) {
    if (depot.name) names.set(hexKey(depot.hex)!, depot.name);
  }
  for (const objective of scene?.objectives ?? []) {
    const named = objective as Hex & { name?: string };
    if (named.name) names.set(hexKey(objective)!, named.name);
  }
  return names;
}

// ---- the state a week leaves behind --------------------------------------

export interface BroadcastUnit {
  id: number;
  name: string;
  side: Side;
  strength: number;
  maxStrength?: number;
  kind: string;
  hex: Hex | null;
  supply: string;
  eliminated?: boolean;
}

function openUnits(scene: Scene | null | undefined): Map<number, BroadcastUnit> {
  const units = new Map<number, BroadcastUnit>();
  for (const unit of scene?.units ?? []) {
    units.set(unit.id, {
      id: unit.id,
      name: unit.name,
      side: unit.side,
      strength: unit.strength,
      maxStrength: unit.max_strength ?? unit.strength,
      kind: unit.kind,
      hex: unit.hex ?? null,
      supply: 'InSupply',
    });
  }
  return units;
}

/** Apply one engine event to the running state. */
export function applyEvent(
  units: Map<number, BroadcastUnit>,
  event: Event | null | undefined,
): { unit: BroadcastUnit; hex?: Hex | null; from?: Hex | null; to?: Hex | null } | null {
  switch (event?.type) {
    case 'move':
    case 'retreat': {
      const unit = units.get(event.unit!);
      if (unit && event.to) unit.hex = event.to;
      return unit ? { unit, from: event.from ?? null, to: event.to } : null;
    }
    case 'elimination': {
      const unit = units.get(event.unit!);
      if (!unit) return null;
      const was = { unit, hex: unit.hex };
      unit.hex = null;
      unit.eliminated = true;
      return was;
    }
    case 'withdrawal': {
      const unit = units.get(event.unit!);
      if (!unit) return null;
      units.delete(unit.id);
      return { unit, hex: unit.hex };
    }
    case 'reinforcement': {
      if (event.unit == null || !event.hex) return null;
      const strength = event.strength ?? 1;
      const unit: BroadcastUnit = {
        id: event.unit,
        name: event.name ?? '?',
        side: event.side ?? 'Allied',
        strength,
        maxStrength: event.max_strength || strength,
        kind: event.kind ?? 'Infantry',
        hex: event.hex,
        supply: 'InSupply',
      };
      units.set(unit.id, unit);
      return { unit, hex: event.hex };
    }
    case 'detached': {
      const parent = units.get(event.parent!);
      if (!parent) return null;
      parent.strength = Math.max(0, parent.strength - (event.strength ?? 0));
      if (event.max_strength) {
        parent.maxStrength = Math.max(0, (parent.maxStrength ?? parent.strength) - event.max_strength);
      }
      return { unit: parent };
    }
    case 'attack':
    case 'airCombat': {
      // The engine subtracts the logged losses from the logged units; a
      // scoreboard that counted opening strength as current strength would print
      // "losses 1/2" beside a number that never moved.
      const attacker = units.get(event.attacker!);
      const defender = units.get(event.defender!);
      if (event.losses) {
        for (const { unit, toe } of event.losses) {
          const lost = units.get(unit);
          if (lost) lost.strength = Math.max(0, lost.strength - toe);
        }
        return attacker ? { unit: attacker } : null;
      }
      // Records made before assaults by several units.
      if (attacker && event.attacker_losses) {
        attacker.strength = Math.max(0, attacker.strength - event.attacker_losses);
      }
      if (defender && event.defender_losses) {
        defender.strength = Math.max(0, defender.strength - event.defender_losses);
      }
      return attacker ? { unit: attacker } : null;
    }
    case 'supply': {
      const unit = units.get(event.unit!);
      if (unit) unit.supply = event.status ?? unit.supply;
      return unit ? { unit } : null;
    }
    case 'supplyCost': {
      const unit = units.get(event.unit!);
      if (unit && event.strength_lost) {
        unit.strength = Math.max(0, unit.strength - event.strength_lost);
      }
      return unit ? { unit } : null;
    }
    default:
      return null;
  }
}

const isLive = (unit: BroadcastUnit | undefined): unit is BroadcastUnit =>
  Boolean(unit && !unit.eliminated && unit.hex);

export interface Control {
  Allied: string[];
  Axis: string[];
  contested: string[];
  unheld: string[];
}

/** Objective control, the rule the engine scores with: a live unit on the hex.
 *
 * One deliberate difference: where the engine takes the first occupant it finds
 * (HashMap order, so which side wins a shared hex is a coin toss), the broadcast
 * calls that hex contested. Which side a coin toss picked is not information. */
export function objectiveControl(
  scene: Scene | null | undefined,
  units: Map<number, BroadcastUnit>,
  names: Map<string, string> = placeNames(scene),
): Control {
  const control: Control = { Allied: [], Axis: [], contested: [], unheld: [] };
  for (const objective of scene?.objectives ?? []) {
    const key = hexKey(objective);
    const here = [...units.values()].filter((unit) => isLive(unit) && hexKey(unit.hex) === key);
    // Objective names live on the map's hexes, the way the engine ships them.
    const name = (objective as Hex & { name?: string }).name ?? (key ? names.get(key) : null) ?? key ?? 'objective';
    const sides = [...new Set(here.map((unit) => unit.side))];
    if (sides.length === 0) control.unheld.push(name);
    else if (sides.length > 1) control.contested.push(name);
    else control[sides[0]].push(name);
  }
  return control;
}

// ---- orders: what each side is trying to do ------------------------------

export interface Goal {
  unit: number;
  side: Side;
  hex: string;
  at: Hex;
  label: string;
  /** The week this goal was first set. */
  since: number;
  /** The last week it was set. */
  last: number;
  refused: boolean;
  error?: string;
  weeksUnchanged: number;
  name?: string | null;
  /** The player's own note from a declared `plan`, shown as the map label. */
  note?: string | null;
  /** A `plan` the player declared, which the engine keeps as state — rather than
   *  the destination of the last order, which is what we infer when nobody
   *  declared one. */
  declared: boolean;
}

/**
 * What each unit is trying to do, week by week.
 *
 * Two sources, in order of authority. A `plan` action is a standing intent the
 * engine stores and echoes back in every later observation, so it *is* state:
 * it stands until the unit is given another plan, whatever moves happen in
 * between. Where nobody declared one — most agents never call `SetPlan` — the
 * goal is the destination of the last order the unit was given, accepted or
 * refused, because a refused order is still the intent that was declared. The
 * map marks the difference: a declared plan is not a guess.
 */
function goalsByTurn(
  record: RecordFile,
  horizon: number,
  scene: Scene,
  snapshots: Map<number, BroadcastUnit>[],
): Goal[][] {
  const names = placeNames(scene);
  type Draft = Omit<Goal, 'weeksUnchanged' | 'declared'>;
  const declared = new Map<number, Draft>();
  const inferred = new Map<number, Draft>();
  const byTurn = new Map<number, RecordDecision[]>();
  for (const decision of record.decisions ?? []) {
    const turn = decision.turn;
    if (turn == null) continue;
    if (!byTurn.has(turn)) byTurn.set(turn, []);
    byTurn.get(turn)!.push(decision);
  }

  const weeks: Goal[][] = [];
  for (let turn = 1; turn <= horizon; turn += 1) {
    const units = snapshots[turn - 1] ?? new Map<number, BroadcastUnit>();
    for (const decision of byTurn.get(turn) ?? []) {
      const orders = [
        ...(decision.accepted ?? []).map((action) => ({ action, refused: false, error: undefined as string | undefined })),
        ...(decision.rejected ?? []).map((rejected) => ({
          action: rejected.action,
          refused: true,
          error: rejected.error,
        })),
      ];
      const each = orders.flatMap((order) => spread(order.action).map((action) => ({ ...order, action })));
      for (const { action, refused, error } of each) {
        const unitId = action.unit ?? action.attacker ?? action.squadron;
        if (unitId == null) continue;
        const unit = units.get(unitId);
        const side = unit?.side ?? (decision.side as Side);

        // A declared plan: the goal is the plan's, and it is sticky.
        if (action.type === 'plan' && action.goal) {
          const hex = action.goal;
          const key = hexKey(hex)!;
          const previous = declared.get(unitId);
          const since = previous && previous.hex === key ? previous.since : turn;
          const note = typeof action.note === 'string' ? action.note.trim() : '';
          const draft: Draft = {
            unit: unitId,
            side,
            hex: key,
            at: hex,
            label: names.get(key) ?? key,
            note: note || null,
            since,
            last: turn,
            refused,
            error: refused ? error : undefined,
          };
          // A refused plan is not state: it says what was wanted, and a later
          // order may say something else.
          if (refused) {
            if (!declared.has(unitId)) inferred.set(unitId, draft);
          } else {
            declared.set(unitId, draft);
            inferred.delete(unitId);
          }
          continue;
        }

        // Otherwise: the destination of this order, unless a plan outranks it.
        if (declared.has(unitId)) continue;
        let hex: Hex | null = null;
        if (action.type === 'move') hex = action.path?.[action.path.length - 1] ?? null;
        else if (action.type === 'attack') {
          hex = typeof action.target === 'number' ? units.get(action.target)?.hex ?? null : action.target ?? null;
        } else if (action.type === 'airRecon' || action.type === 'bomb') {
          hex = typeof action.target === 'object' && action.target !== null ? action.target : null;
        }
        if (!hex) continue;
        const key = hexKey(hex)!;
        const previous = inferred.get(unitId);
        // A goal that moved to a new hex starts its count again; one that comes
        // back to an old hex has still been re-declared, so it is not "unchanged".
        const since = previous && previous.hex === key && previous.last === turn - 1 ? previous.since : turn;
        inferred.set(unitId, {
          unit: unitId,
          side,
          hex: key,
          at: hex,
          label: names.get(key) ?? key,
          since,
          last: turn,
          refused: !!refused,
          error: refused ? error : undefined,
        });
      }
    }

    const standing: Goal[] = [];
    for (const [unitId, goal] of inferred) {
      const unit = units.get(unitId);
      if (!isLive(unit) || goal.last < Math.max(1, turn - 24)) continue;
      standing.push({ ...goal, weeksUnchanged: turn - goal.since + 1, declared: false });
    }
    for (const [unitId, goal] of declared) {
      const unit = units.get(unitId);
      if (!isLive(unit)) continue;
      standing.push({ ...goal, weeksUnchanged: turn - goal.since + 1, declared: true });
    }
    weeks.push(standing);
  }
  return weeks;
}

// ---- the whole story -----------------------------------------------------

export interface Refusal {
  code: string;
  action?: RecordAction;
  error?: string;
}

export interface SideWeek {
  units: number;
  strength: number;
  inSupply: number;
  outOfSupply: number;
  /** Standing supply priority list after this week's accepted orders. */
  supply_order: number[];
  /** Standing truck assignments after this week's accepted orders. */
  truck_order: TruckAssignment[];
  /** Accepted `plan` actions: standing intents the side chose to declare. */
  plans: number;
  moves: number;
  attacks: number;
  /** Accepted `pass` actions, as submitted: agents often add filler passes
   *  beside real moves, so this is activity telemetry and not idle turns. */
  passes: number;
  refusals: number;
  refused: Refusal[];
}

export interface WeekAttack {
  attacker: string | null;
  defender: string | null;
  odds: string | null;
  losses: [number, number];
  result: string | null;
}

export interface WeekLoss {
  name?: string;
  side?: Side;
  unit?: number;
}

export interface Dump {
  hex: Hex;
  side: Side;
  stock: SupplyStock;
}

export interface Week {
  turn: number;
  sides: Record<Side, SideWeek>;
  objectives: Control;
  convoy: number;
  attacks: WeekAttack[];
  losses: WeekLoss[];
  /** Forward supply dumps standing at the end of the week, with their stock. */
  dumps: Dump[];
  goals: Goal[];
}

export interface Story {
  horizon: number;
  /** The board the game opened on, so week 1 is not "everything captured". */
  opening: Control;
  weeks: Week[];
  places: Map<string, string>;
  winner: Side | null;
}

/** The weeks a playhead has reached: future weeks stay hidden so a replay is not
 *  spoiled by its own sparklines or commentary. */
export function weeksUpTo(weeks: Week[], turn: number): Week[] {
  return weeks.filter((week) => week.turn <= turn);
}

/** An assault as one attack order for each unit in it, aimed at its hex. */
export function spread(action: RecordAction | null | undefined): RecordAction[] {
  if (!action) return [];
  if (action.type !== 'assault') return [action];
  return (action.assaults ?? []).flatMap((assault) =>
    assault.attackers.map(({ unit }): RecordAction => ({ type: 'attack', unit, target: assault.hex })),
  );
}

/** One record, cut into weeks. Each week carries the state the broadcast shows:
 *  who holds what, strength and supply, what each side ordered, and which goals
 *  went unchanged. */
export function buildStory(record: RecordFile, scene: Scene): Story {
  // Two different numbers: the campaign's length (the horizon, what "week 12 of
  // 111" means) and the weeks actually played (a game can end early).
  const horizon = Math.max(1, record?.horizon ?? scene?.horizon ?? 1);
  const played = Math.max(1, record?.turns ?? horizon);
  const places = placeNames(scene);
  const units = openUnits(scene);
  // The board the game opened on: without it, week 1 reports every occupied
  // objective as a capture.
  const opening = objectiveControl(scene, units, places);
  const snapshots: Map<number, BroadcastUnit>[] = [];
  const supplyOrders: Record<Side, number[]> = { Allied: [], Axis: [] };
  const truckOrders: Record<Side, TruckAssignment[]> = { Allied: [], Axis: [] };
  const dumps = new Map<string, Dump>();
  const dumpKey = (hex: Hex): string => `${hex.q},${hex.r}`;
  const byTurn = new Map<number, Event[]>();
  for (const event of record?.events ?? []) {
    if (event.turn == null) continue;
    if (!byTurn.has(event.turn)) byTurn.set(event.turn, []);
    byTurn.get(event.turn)!.push(event);
  }

  const weeks: Week[] = [];
  for (let turn = 1; turn <= played; turn += 1) {
    const turnEvents = byTurn.get(turn) ?? [];
    for (const event of turnEvents) {
      applyEvent(units, event);
      if (
        event.type === 'truckOrder' &&
        (event.side === 'Allied' || event.side === 'Axis') &&
        event.assignments
      ) {
        truckOrders[event.side] = [...event.assignments];
      }
      if (event.type === 'dumpBuilt' && event.hex && event.side) {
        dumps.set(dumpKey(event.hex), { hex: event.hex, side: event.side, stock: emptyStock() });
      } else if (event.type === 'dumpStocked' && event.to && event.resource) {
        const dump = dumps.get(dumpKey(event.to));
        if (dump && typeof event.stock === 'number') {
          dump.stock = { ...dump.stock, [event.resource]: event.stock };
        }
      } else if (event.type === 'dumpStock' && event.hex) {
        const dump = dumps.get(dumpKey(event.hex));
        if (dump && typeof event.stock === 'object') dump.stock = event.stock;
      } else if (event.type === 'dumpLost' && event.hex) {
        dumps.delete(dumpKey(event.hex));
      }
    }
    snapshots.push(new Map([...units].map(([id, unit]) => [id, { ...unit }])));
    const sides = {} as Record<Side, SideWeek>;
    for (const side of ['Allied', 'Axis'] as Side[]) {
      const mine = [...units.values()].filter((unit) => isLive(unit) && unit.side === side);
      const decisions = (record.decisions ?? []).filter((d) => d.turn === turn && d.side === side);
      const accepted = decisions.flatMap((d) => d.accepted ?? []);
      const refused: RejectedAction[] = decisions.flatMap((d) => d.rejected ?? []);
      for (const action of accepted) {
        if (action.type === 'supplyOrder') supplyOrders[side] = [...(action.units ?? [])];
      }
      sides[side] = {
        units: mine.length,
        strength: mine.reduce((sum, unit) => sum + (unit.strength ?? 0), 0),
        inSupply: mine.filter((unit) => String(unit.supply).toLowerCase() === 'insupply').length,
        outOfSupply: mine.filter((unit) => String(unit.supply).toLowerCase() === 'outofsupply').length,
        supply_order: [...supplyOrders[side]],
        truck_order: [...truckOrders[side]],
        plans: accepted.filter((a) => a.type === 'plan').length,
        moves: accepted.filter((a) => a.type === 'move').length,
        attacks: accepted.filter((a) => a.type === 'attack' || a.type === 'assault').length,
        passes: accepted.filter((a) => a.type === 'pass').length,
        refusals: refused.length,
        refused: refused.map((rejected) => ({
          // The record's `code` is authoritative; the `error` string is what the
          // player saw.
          code: rejected.code ?? splitError(rejected.error).code,
          action: rejected.action,
          error: rejected.error,
        })),
      };
    }
    const snapshot = snapshots[snapshots.length - 1];
    const nameOf = (id: number | undefined): string | null =>
      id == null ? null : snapshot.get(id)?.name ?? `unit ${id}`;
    weeks.push({
      turn,
      sides,
      objectives: objectiveControl(scene, units, places),
      convoy: turnEvents.filter((e) => e.type === 'convoy').reduce((sum, e) => sum + (e.tons ?? 0), 0),
      attacks: turnEvents
        .filter((e) => e.type === 'attack')
        .map((e) => ({
          attacker: nameOf(e.attacker),
          defender: nameOf(e.defender),
          odds:
            e.odds_numerator != null && e.odds_denominator != null
              ? `${e.odds_numerator}:${e.odds_denominator}`
              : null,
          losses: [e.attacker_losses ?? 0, e.defender_losses ?? 0] as [number, number],
          result: e.result ?? null,
        })),
      losses: turnEvents
        .filter((e) => e.type === 'elimination')
        .map((e) => ({ name: e.name, side: e.side, unit: e.unit })),
      dumps: [...dumps.values()]
        .map((dump) => ({ ...dump, hex: { ...dump.hex } }))
        .sort((a, b) => a.side.localeCompare(b.side) || a.hex.r - b.hex.r || a.hex.q - b.hex.q),
      goals: [],
    });
  }

  const goals = goalsByTurn(record, played, scene, snapshots);
  for (const week of weeks) {
    week.goals = (goals[week.turn - 1] ?? []).map((goal) => ({
      ...goal,
      name: snapshots[week.turn - 1]?.get(goal.unit)?.name ?? null,
    }));
  }
  return { horizon, opening, weeks, places, winner: record?.winner ?? null };
}
