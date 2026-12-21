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
  water_capacity: number;
  hex: Hex | null;
  has_attacked: boolean;
  contact?: boolean;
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
  target?: Hex;
  squadron?: number;
  revealed?: number[];
  result?: string;
  reason?: string;
  amount?: number;
  rate_percent?: number;
  tons?: number;
  status?: string;
  error?: string;
  note?: string;
  subject?: string;
  hex?: Hex;
  kind?: string;
  strength?: number;
  intercepted?: boolean;
  supply_hit?: number;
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
}

export type WsMessage =
  | {
      type: 'snapshot';
      scenario: string;
      horizon: number;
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
  | { type: 'done'; winner: Side | null; turns: number; illegal_allied: number; illegal_axis: number }
  | { type: 'control'; turn: number; stage: number; waiting: boolean; running: boolean; finished: boolean }
  | { type: 'decision'; decision: import('./story.ts').RecordDecision }
  | { type: 'history'; events: Event[]; decisions: Array<import('./story.ts').RecordDecision> }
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
