export type Resource = 'ammo' | 'fuel' | 'stores' | 'water';

export type SupplyStock = Record<Resource, number>;

export const emptyStock = (): SupplyStock => ({ ammo: 0, fuel: 0, stores: 0, water: 0 });

export const describeStock = (stock: SupplyStock): string =>
  `${stock.ammo} ammo, ${stock.fuel} fuel, ${stock.stores} stores, ${stock.water} water`;

export type Side = 'Allied' | 'Axis';
export type Terrain =
  | 'Sea'
  | 'Clear'
  | 'Desert'
  | 'Rough'
  | 'Mountain'
  | 'SaltMarsh'
  | 'RockGravel'
  | 'HeavyVegetation'
  | 'Delta'
  | 'Swamp'
  | 'Escarpment'
  | 'Road'
  | 'Track'
  | 'Coast'
  | 'Oasis'
  | 'Village'
  | 'MajorCity';

export interface Hex {
  q: number;
  r: number;
}

export interface TruckAssignment {
  unit?: number;
  route?: Hex;
  points: number;
}

export type Site =
  | { kind: 'depot'; side: Side; name: string; capacity: number }
  | { kind: 'objective'; name: string }
  // A port that is also a victory objective: Tobruk, Bardia, Sollum, Alexandria.
  | { kind: 'depotObjective'; side: Side; name: string; capacity: number };

export interface MapHex {
  hex: Hex;
  terrain: Terrain;
  name: string | null;
  site: Site | null;
}

export interface GameMap {
  rows: number;
  cols: number;
  hexes: MapHex[];
  depots: Hex[];
  objectives: Hex[];
}

export interface DepotView {
  hex: Hex;
  name: string;
  side: Side;
  capacity: number;
  forward?: boolean;
}

export interface Unit {
  id: number;
  name: string;
  side: Side;
  nationality: string;
  kind: string;
  strength: number;
  max_strength: number;
  movement: number;
  movement_allowance: number;
  fuel: number;
  fuel_capacity: number;
  supply: string;
  missions: number;
  missions_allowance: number;
  ammo: number;
  ammo_capacity: number;
  water: number;
  hex: Hex | null;
  has_attacked: boolean;
  contact?: boolean;
  cohesion?: number;
  morale?: number;
}

export interface Outcome {
  winner: Side | null;
  reason: string;
  allied_score: number;
  axis_score: number;
}

export interface Event {
  type: string;
  turn?: number;
  side?: Side;
  unit?: number;
  name?: string;
  from?: Hex;
  to?: Hex;
  attacker?: number;
  defender?: number;
  /** An assault: every unit on each side, and what each lost. */
  attackers?: number[];
  defenders?: number[];
  losses?: { unit: number; toe: number }[];
  target?: Hex;
  squadron?: number;
  revealed?: number[];
  result?: string;
  reason?: string;
  amount?: number;
  rate_percent?: number;
  tons?: number;
  capacity?: number;
  /** `dumpStocked`: points of `resource`. `dumpStock`, `dumpLost`: every commodity. */
  stock?: number | SupplyStock;
  resource?: Resource;
  by?: Side;
  status?: string;
  demand?: number;
  by_truck?: boolean;
  assignments?: TruckAssignment[];
  strength_lost?: number;
  units?: number[];
  error?: string;
  note?: string;
  subject?: string;
  hex?: Hex;
  kind?: string;
  strength?: number;
  max_strength?: number;
  parent?: number;
  parent_name?: string;
  child?: number;
  child_name?: string;
  intercepted?: boolean;
  supply_hit?: number;
  capacity_hit?: number;
  attacker_losses?: number;
  defender_losses?: number;
  turn_horizon?: number;
  odds_numerator?: number;
  odds_denominator?: number;
  outcome?: Outcome;
}

export interface PlayerMemoryInfo {
  player: string;
  mode: string;
  reachable: boolean;
  games: number | null;
}

export interface ProviderProfileInfo {
  id: string;
  name?: string | null;
  provider: string;
  base_url?: string | null;
  has_api_key: boolean;
}

export interface PlayerInfo {
  id: string;
  name: string;
  provider: string | null;
  provider_id?: string | null;
  provider_name?: string | null;
  model: string;
  thinking: {
    reasoning_effort?: string | null;
    temperature: number;
    max_tokens?: number | null;
    json_mode?: boolean | null;
  };
  memory: PlayerMemoryInfo | null;
  has_api_key?: boolean;
}

export interface ControlInfo {
  turn: number;
  stage: number;
  waiting: boolean;
  running: boolean;
  finished: boolean;
  cancelled: boolean;
}

/** A piece of a model call. `asked` opens a call; its text is the full input prompt. */
export interface ThoughtPart {
  kind: 'asked' | 'thinking' | 'reply' | 'retrying' | 'forced' | 'failed';
  text: string;
}
export interface ModelCall {
  side: Side;
  turn: number;
  parts: ThoughtPart[];
}

/** What one side's model has used so far. A turn here is one request to the model. */
export interface SeatUsage {
  agentTurns: number;
  /** Includes the cached ones. */
  inputTokens: number;
  cachedTokens: number;
  /** Includes the reasoning ones. */
  outputTokens: number;
  reasoningTokens: number;
  /** Time spent waiting on the model. */
  modelMs: number;
  /** Left out when some call had no known price. */
  costUsd?: number | null;
  /** Some of the cost comes from list prices, not from what was charged. */
  estimated: boolean;
  /** Calls the provider gave no token count for. */
  uncounted: number;
  unpriced: number;
}

export type WsMessage =
  | {
      type: 'snapshot';
      scenario: string;
      horizon: number;
      turn_time_limit_secs?: number | null;
      map: GameMap;
      objectives: Hex[];
      depots: DepotView[];
      allied: string;
      axis: string;
      turn: number;
      stage: number;
      active: Side;
      winner: Side | null;
      game_over: boolean;
      units: Unit[];
    }
  | {
      type: 'events';
      events: Event[];
      /** Index of the first event in the game's event list, on live streams. */
      start?: number;
    }
  | { type: 'state'; units: Unit[]; turn: number; stage: number; active: Side; winner: Side | null; game_over: boolean }
  | { type: 'done'; winner: Side | null; turns: number; illegal_allied: number; illegal_axis: number; cancelled: boolean }
  | { type: 'control'; turn: number; stage: number; waiting: boolean; running: boolean; finished: boolean; cancelled: boolean }
  | { type: 'decision'; decision: import('./story.ts').RecordDecision }
  | { type: 'history'; events: Event[]; decisions: Array<import('./story.ts').RecordDecision> }
  | { type: 'thought'; seq: number; side: Side; turn: number; part: ThoughtPart }
  | { type: 'transcript'; calls: ModelCall[] }
  | { type: 'usage'; allied: SeatUsage; axis: SeatUsage }
  | { type: 'error'; message: string };

export interface GameSummary {
  winner: Side | null;
  reason: string;
  turns: number;
  allied_score: number;
  axis_score: number;
  illegal_allied: number;
  illegal_axis: number;
  moves: number;
  attacks: number;
  air_recons: number;
  supply_checks: number;
  out_of_supply: number;
  evaporation: number;
  pasta: number;
  allied_eliminations: string[];
  axis_eliminations: string[];
  reinforcements: string[];
  attack_results: string[];
  bombs: number;
  air_combats: number;
  convoy_tons: number;
  timeline: string[];
}

export interface AnalysisResponse {
  allied: string;
  axis: string;
  summary: GameSummary;
  narrative: string;
}
