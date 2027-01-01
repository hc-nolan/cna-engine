// A model's reply, read as the orders it holds.
//
// The server decides what counts as a plan (`parse_plan` in
// `crates/models/src/adapter.rs`). This reads the same spellings for display
// only, and reads them while the reply is still arriving.

import { describeTruckOrder, depotNameOf, hexDistance, whereabouts, worldX, worldY } from './campaign.ts';
import type { Campaign, FrameUnit } from './campaign.ts';
import type { Hex, Resource, SupplyStock, TruckAssignment } from './types';

export type OrderKind = 'move' | 'plan' | 'attack' | 'losses' | 'airRecon' | 'bomb' | 'supplyOrder' | 'truckOrder' | 'buildDump' | 'stockDump' | 'convoyOrder' | 'declareInitiative' | 'pass' | 'endTurn';

export interface PlanOrder {
  kind: OrderKind;
  unit: number | null;
  /** A hex, a unit, or a place the model named instead of a hex. */
  target: Hex | number | string | null;
  note: string;
  airSupport: number[];
  /** Supply order priority list, highest first. */
  units: number[];
  /** Truck points assigned to formations or depot routes. */
  assignments: TruckAssignment[];
  /** `stockDump`: source depot hex, target dump hex and points moved. */
  from: Hex | null;
  to: Hex | null;
  points: number;
  /** The commodity a `stockDump` moves. */
  resource: Resource;
  /** `convoyOrder`: share of convoy tonnage loaded with each commodity. */
  mix: Omit<SupplyStock, 'water'>;
  /** `declareInitiative`: whether the holder moves first. */
  moveFirst: boolean;
}

function asResource(value: unknown): Resource {
  const name = typeof value === 'string' ? value.toLowerCase() : '';
  return name === 'ammo' || name === 'fuel' || name === 'water' ? name : 'stores';
}

type Json = Record<string, unknown>;

const KINDS: Record<string, OrderKind> = {
  move: 'move', march: 'move', advance: 'move', movetounit: 'move', relocate: 'move',
  attack: 'attack', assault: 'attack', engage: 'attack', barrage: 'attack', closeassault: 'attack',
  allocatelosses: 'losses',
  airrecon: 'airRecon', recon: 'airRecon', reconnaissance: 'airRecon', airreconn: 'airRecon',
  bomb: 'bomb', bombing: 'bomb', airbomb: 'bomb', bombard: 'bomb',
  plan: 'plan', setplan: 'plan', intent: 'plan', setobjective: 'plan',
  supplyorder: 'supplyOrder', supplyorders: 'supplyOrder', supply: 'supplyOrder', supplypriority: 'supplyOrder',
  truckorder: 'truckOrder', truckorders: 'truckOrder', truckassignment: 'truckOrder', truckassignments: 'truckOrder', truck: 'truckOrder', trucks: 'truckOrder',
  builddump: 'buildDump', buildsupplydump: 'buildDump', constructdump: 'buildDump', dump: 'buildDump',
  stockdump: 'stockDump', supplydump: 'stockDump', movedump: 'stockDump', movesupply: 'stockDump', transferstock: 'stockDump',
  convoyorder: 'convoyOrder', convoy: 'convoyOrder', convoymix: 'convoyOrder',
  declareinitiative: 'declareInitiative', initiative: 'declareInitiative', declare: 'declareInitiative',
  pass: 'pass', hold: 'pass', skip: 'pass',
  endturn: 'endTurn', end: 'endTurn', done: 'endTurn', finishturn: 'endTurn',
};

const asId = (value: unknown): number | null => {
  if (typeof value === 'number') return Number.isInteger(value) ? value : null;
  if (typeof value === 'string' && /^-?\d+$/.test(value.trim())) return Number(value.trim());
  return null;
};
const asNumber = (value: unknown): number | null => {
  if (typeof value === 'number') return Number.isFinite(value) ? value : null;
  if (typeof value === 'string' && /^-?\d+(?:\.\d+)?$/.test(value.trim())) return Number(value.trim());
  return null;
};

function asHex(value: unknown): Hex | null {
  const target = asTarget(value);
  return target && typeof target === 'object' ? target : null;
}

function asTarget(value: unknown): PlanOrder['target'] {
  if (typeof value === 'number') return value;
  if (typeof value === 'string') {
    const pair = /^\s*(-?\d+)[\s,;]+(-?\d+)\s*$/.exec(value);
    return pair ? { q: Number(pair[1]), r: Number(pair[2]) } : value.trim() || null;
  }
  if (Array.isArray(value)) {
    return value.length === 2 && value.every((n) => typeof n === 'number') ? { q: value[0], r: value[1] } : null;
  }
  const { q, r } = (value ?? {}) as Json;
  return typeof q === 'number' && typeof r === 'number' ? { q, r } : null;
}

/** An assault is one attack order for each unit in each hex. */
function asOrders(o: Json): PlanOrder[] {
  const parts: Json[] = Array.isArray(o.assaults)
    ? (o.assaults as Json[]).flatMap((assault) =>
        (Array.isArray(assault?.attackers) ? (assault.attackers as Json[]) : []).map((attacker) => ({
          type: 'attack',
          attacker: attacker?.unit,
          target: assault.hex,
          airSupport: assault.airSupport,
        })),
      )
    : [o];
  return parts.map(asOrder).filter((order): order is PlanOrder => order !== null);
}

function asOrder(o: Json): PlanOrder | null {
  const named = [o.type, o.action, o.kind, o.name, o.command].find((v) => typeof v === 'string') as string | undefined;
  const key = (named ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
  const kind = Object.prototype.hasOwnProperty.call(KINDS, key) ? KINDS[key] : null;
  if (!kind) return null;
  const path = Array.isArray(o.path) ? o.path[o.path.length - 1] : undefined;
  const target =
    kind === 'move' ? path ?? o.to ?? o.target ?? o.destination
    : kind === 'plan' ? o.goal ?? o.to ?? o.target ?? o.destination
    : o.target ?? o.victim ?? o.defender;
  const actor = kind === 'attack' ? o.attacker : kind === 'airRecon' || kind === 'bomb' ? o.squadron : undefined;
  const rawUnits = o.units ?? o.unitIds ?? o.unit_ids ?? o.unitId ?? o.unit_id ?? o.order ?? o.priority ?? o.unit ?? o.id;
  const units = (Array.isArray(rawUnits) ? rawUnits : rawUnits == null ? [] : [rawUnits])
    .map((n) => asId(n))
    .filter((n): n is number => n !== null);
  const listed = o.assignments ?? o.trucks ?? o.truckAssignments ?? o.truck_assignments ?? o.order;
  const singleTarget = o.unit ?? o.unitId ?? o.unit_id ?? o.route ?? o.depot ?? o.hex;
  const rawAssignments =
    kind === 'truckOrder' && listed == null && singleTarget != null
      ? [{ unit: o.unit ?? o.unitId ?? o.unit_id, route: o.route ?? o.depot ?? o.hex, points: o.points }]
      : listed;
  const items = rawAssignments == null ? [] : Array.isArray(rawAssignments) ? rawAssignments : [rawAssignments];
  const lost = kind === 'losses' && Array.isArray(o.losses) ? (o.losses as Json[]) : [];
  const assignments =
    kind === 'losses'
      ? lost.flatMap((item) => {
          const unit = asId(item?.unit);
          const points = asNumber(item?.toe);
          return unit !== null && points !== null ? [{ unit, points }] : [];
        })
      : kind === 'truckOrder'
      ? items
          .map((item): TruckAssignment | null => {
            if (!item || typeof item !== 'object') return null;
            const a = item as Json;
            const points = asNumber(a.points);
            if (points === null) return null;
            const unit = asId(a.unit ?? a.unitId ?? a.unit_id ?? a.id);
            if (unit !== null) return { unit, points };
            const route = asTarget(a.route ?? a.depot ?? a.hex);
            if (route && typeof route === 'object') return { route, points };
            return null;
          })
          .filter((a): a is TruckAssignment => a !== null)
      : [];
  return {
    kind,
    unit: kind === 'supplyOrder' || kind === 'truckOrder' || kind === 'stockDump' || kind === 'convoyOrder'
      ? null
      : asId(actor ?? o.unit ?? o.unitId ?? o.unit_id ?? o.id),
    target: asTarget(target),
    note: typeof o.note === 'string' ? o.note.trim() : '',
    airSupport: Array.isArray(o.airSupport) ? o.airSupport.filter((n): n is number => typeof n === 'number') : [],
    units,
    assignments,
    from: kind === 'stockDump' ? asHex(o.from ?? o.source ?? o.fromHex) : null,
    to: kind === 'stockDump' ? asHex(o.to ?? o.dump ?? o.target ?? o.hex) : null,
    points: kind === 'stockDump' ? asNumber(o.points ?? o.amount ?? o.supply) ?? 0 : 0,
    resource: asResource(o.resource ?? o.cargo ?? (o.fuel === true ? 'fuel' : undefined)),
    mix: {
      ammo: asNumber(o.ammoPercent ?? o.ammo_percent ?? o.ammo) ?? 0,
      fuel: asNumber(o.fuelPercent ?? o.fuel_percent ?? o.fuel) ?? 0,
      stores: asNumber(o.storesPercent ?? o.stores_percent ?? o.stores) ?? 0,
    },
    moveFirst: (o.moveFirst ?? o.move_first ?? o.first) !== false,
  };
}

const ACTION_KEYS = new Set(['actions', 'plan', 'orders', 'moves']);

/** End of the balanced JSON block starting at `start`, or null while it is unterminated. */
function jsonEnd(text: string, start: number): number | null {
  const closers: string[] = [];
  let quoted = false;
  let escaped = false;
  for (let i = start; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (escaped) escaped = false;
      else if (c === '\\') escaped = true;
      else if (c === '"') quoted = false;
      continue;
    }
    if (c === '"') quoted = true;
    else if (c === '[') closers.push(']');
    else if (c === '{') closers.push('}');
    else if (c === ']' || c === '}') {
      if (closers.pop() !== c) return null;
      if (!closers.length) return i;
    }
  }
  return null;
}

/** Whether a bracket starts something shaped like the plan, rather than prose that happens to use brackets. */
function looksLikePlan(text: string, start: number): boolean {
  const rest = text.slice(start + 1).trimStart();
  return text[start] === '[' ? rest.startsWith('{') || rest.startsWith(']') : rest.startsWith('"');
}

/** A wrapper object's own prose fields, such as {"commentary": ..., "actions": [...]}. */
function wrapperProse(value: unknown): string {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return '';
  const obj = value as Json;
  if (asOrders(obj).length) return '';
  return Object.entries(obj)
    .filter(([key, v]) => !ACTION_KEYS.has(key) && typeof v === 'string')
    .map(([, v]) => (v as string).trim())
    .filter(Boolean)
    .join('\n\n');
}

/** Orders from a JSON array, an actions wrapper, or a single order object; empty if none. */
function ordersInValue(value: unknown): PlanOrder[] {
  const items: unknown[] = Array.isArray(value)
    ? value
    : value && typeof value === 'object'
      ? (Object.entries(value as Json).find(([key, v]) => ACTION_KEYS.has(key) && Array.isArray(v))?.[1] as unknown[] | undefined) ?? []
      : [];
  return items.flatMap((item) => (item && typeof item === 'object' ? asOrders(item as Json) : []));
}

interface PlanBlock {
  start: number;
  end: number;
  orders: PlanOrder[];
  commentary: string;
}

interface PartialBlock {
  start: number;
  orders: PlanOrder[];
}

/** Orders from complete `{...}` objects in an in-progress block. */
function ordersInPartial(text: string, start: number): PlanOrder[] {
  const orders: PlanOrder[] = [];
  const starts: number[] = [];
  let quoted = false;
  for (let i = start; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '\\') i++;
      else if (c === '"') quoted = false;
    } else if (c === '"') quoted = starts.length > 0;
    else if (c === '{') starts.push(i);
    else if (c === '}' && starts.length) {
      const begin = starts.pop()!;
      try {
        orders.push(...asOrders(JSON.parse(text.slice(begin, i + 1)) as Json));
      } catch {
        // Not JSON, so not an order.
      }
    }
  }
  return orders;
}

function parseBlock(slice: string): { list: boolean; orders: PlanOrder[]; commentary: string } | null {
  let value: unknown;
  try {
    value = JSON.parse(slice);
  } catch {
    return null;
  }
  if (Array.isArray(value)) {
    const orders = ordersInValue(value);
    return orders.length ? { list: true, orders, commentary: '' } : null;
  }
  if (!value || typeof value !== 'object') return null;
  const obj = value as Json;
  const wrapped = Object.entries(obj).some(([key, v]) => ACTION_KEYS.has(key) && Array.isArray(v));
  if (wrapped) {
    const orders = ordersInValue(obj);
    return orders.length ? { list: true, orders, commentary: wrapperProse(obj) } : null;
  }
  const single = asOrders(obj);
  return single.length ? { list: false, orders: single, commentary: '' } : null;
}

interface PlanScan {
  lists: PlanBlock[];
  singles: PlanBlock[];
  partial: PartialBlock | null;
}

function scanPlan(text: string): PlanScan {
  const lists: PlanBlock[] = [];
  const singles: PlanBlock[] = [];
  let partial: PartialBlock | null = null;
  let i = 0;
  while (i < text.length) {
    if ((text[i] !== '[' && text[i] !== '{') || !looksLikePlan(text, i)) {
      i++;
      continue;
    }
    const end = jsonEnd(text, i);
    if (end === null) {
      partial = { start: i, orders: ordersInPartial(text, i) };
      break;
    }
    const block = parseBlock(text.slice(i, end + 1));
    if (block) {
      const entry = { start: i, end, orders: block.orders, commentary: block.commentary };
      if (block.list) lists.push(entry);
      else singles.push(entry);
    }
    i = end + 1;
  }
  return { lists, singles, partial };
}

function selectedBlock(scan: PlanScan): PlanBlock | PartialBlock | null {
  return scan.lists[scan.lists.length - 1] ?? scan.partial ?? scan.singles[scan.singles.length - 1] ?? null;
}

function cleanProse(text: string): string {
  return text.replace(/```[a-zA-Z0-9_-]*/g, '').replace(/\n{3,}/g, '\n\n').trim();
}

/** Every finished order in the selected plan block, in the order written. Prose and half-written orders are passed over. */
export function readOrders(text: string): PlanOrder[] {
  return selectedBlock(scanPlan(text))?.orders ?? [];
}

/** Text the model wrote outside the selected plan block, including a wrapper's own prose fields. */
export function readProse(text: string): string {
  const chosen = selectedBlock(scanPlan(text));
  if (!chosen) return cleanProse(text);
  if (!('end' in chosen)) return cleanProse(text.slice(0, chosen.start));
  const before = text.slice(0, chosen.start);
  const after = text.slice(chosen.end + 1);
  return cleanProse(before + chosen.commentary + after);
}

export interface PlanLine {
  kind: OrderKind;
  text: string;
  note: string;
  /** For a move: how far, and which way on the map in degrees clockwise from east. */
  hexes: number | null;
  heading: number | null;
}

/** Orders given one after another to the same unit. */
export interface PlanGroup {
  id: number | null;
  name: string;
  unit: FrameUnit | null;
  lines: PlanLine[];
}

/** The orders in words, with units where they stood when week `turn` began. */
export function describePlan(campaign: Campaign | null, turn: number, orders: PlanOrder[]): PlanGroup[] {
  const units = new Map<number, FrameUnit>();
  for (const u of campaign?.frames[0]?.units ?? []) units.set(u.id, u);
  const before = campaign && campaign.frames[Math.min(Math.max(turn - 1, 0), campaign.frames.length - 1)];
  const at = new Map<number, Hex>();
  for (const u of before?.units ?? []) {
    units.set(u.id, u);
    at.set(u.id, u.hex);
  }
  const nameOf = (id: number): string => units.get(id)?.name ?? `Unit ${id}`;
  const depotName = (route: Hex): string =>
    campaign ? depotNameOf(campaign, route) : `hex ${route.q}, ${route.r}`;
  const place = (target: PlanOrder['target']): string => {
    if (target === null) return 'an unclear target';
    if (typeof target === 'number') return nameOf(target);
    if (typeof target === 'string') return target;
    return campaign ? whereabouts(campaign, target) : `hex ${target.q}, ${target.r}`;
  };

  const groups: PlanGroup[] = [];
  for (const { kind, unit: id, target, note, airSupport, units: priority, assignments, from, to, points, resource, mix, moveFirst } of orders) {
    const line: PlanLine = { kind, text: '', note, hexes: null, heading: null };
    if (kind === 'buildDump') {
      line.text = 'Build a forward supply dump';
    } else if (kind === 'stockDump') {
      line.text = `Stock dump: move ${points} ${resource} from ${place(from)} to ${place(to)}`;
    } else if (kind === 'declareInitiative') {
      line.text = `Initiative: move ${moveFirst ? 'first' : 'last'}`;
    } else if (kind === 'convoyOrder') {
      line.text = `Convoy order: load ${mix.ammo}% ammo, ${mix.fuel}% fuel, ${mix.stores}% stores`;
    } else if (kind === 'supplyOrder') {
      line.text = priority.length
        ? `Supply order: ${priority.map(nameOf).join(' → ')}`
        : 'Supply order: none (all units go short)';
    } else if (kind === 'truckOrder') {
      line.text = assignments.length
        ? `Truck order: ${describeTruckOrder(assignments, nameOf, depotName)}`
        : 'Truck order: none (no trucks assigned)';
    } else if (kind === 'move') {
      line.text = `Move to ${place(target)}`;
      const from = id !== null ? at.get(id) : undefined;
      if (from && target !== null && typeof target === 'object') {
        line.hexes = hexDistance(from, target);
        if (line.hexes > 0) {
          line.heading = Math.round((Math.atan2(worldY(target) - worldY(from), worldX(target) - worldX(from)) * 180) / Math.PI);
        }
        at.set(id!, target);
      }
    } else if (kind === 'plan') line.text = `Goal: ${place(target)}`;
    else if (kind === 'attack') {
      line.text = `Attack ${place(target)}`;
      if (airSupport.length) line.text += `, with air support from ${airSupport.map(nameOf).join(' and ')}`;
    } else if (kind === 'losses') {
      line.text = `Take losses: ${assignments.map((a) => `${a.points} from ${nameOf(a.unit!)}`).join(', ')}`;
    } else if (kind === 'airRecon') line.text = `Scout ${place(target)}`;
    else if (kind === 'bomb') line.text = `Bomb ${place(target)}`;
    else if (kind === 'pass') line.text = 'Pass';
    else line.text = kind === 'endTurn' ? 'End the week' : kind === 'truckOrder' ? 'Truck order' : 'Supply order';

    const sideLevel = kind === 'losses' || kind === 'supplyOrder' || kind === 'truckOrder' || kind === 'stockDump' || kind === 'convoyOrder' || kind === 'declareInitiative' || kind === 'pass' || kind === 'endTurn';
    const owner = sideLevel ? null : id;
    const last = groups[groups.length - 1];
    if (last && owner !== null && last.id === owner) last.lines.push(line);
    else {
      const name =
        kind === 'supplyOrder' ? 'Supply order'
        : kind === 'truckOrder' ? 'Truck order'
        : kind === 'stockDump' ? 'Stock dump'
        : kind === 'convoyOrder' ? 'Convoy order'
        : kind === 'declareInitiative' ? 'Initiative'
        : owner !== null ? nameOf(owner)
        : sideLevel ? '' : 'Unnamed unit';
      groups.push({ id: owner, name, unit: owner !== null ? units.get(owner) ?? null : null, lines: [line] });
    }
  }
  return groups;
}
