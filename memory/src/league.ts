/**
 * The league: every finished game as a node, every player as an edge.
 *
 * Player memory lives in one store per player (`players/<id>/graph.rl`), which is
 * what keeps two agents from reading each other's notes. A league table cannot
 * live there for the same reason, so it gets its own store at the root: games,
 * who played which side, and how they did.
 *
 * Keeping it as a graph rather than a table is not decoration: "which memory arm
 * wins when the model is held fixed" and "does a player improve with games
 * played" are both traversals, and the demo can show the same answer the
 * leaderboard prints.
 */
import { Store } from './store.ts';

export type Side = 'Allied' | 'Axis';

export interface PlayerResult {
  player: string;
  side: Side;
  /** win | loss | draw */
  result: string;
  orders: number;
  refused: number;
  model?: string;
  /** off | transcript | graph | both */
  mode?: string;
  /** Cards this player's own memory produced during the game. */
  recalls?: number;
  blocks?: number;
  /** Knowledge the post-game extraction wrote: procedures + doctrines + facts. */
  learned?: number;
}

export interface GameResult {
  id: string;
  scenario: string;
  seed: number;
  turns: number;
  winner: Side | null;
  /** ISO timestamp. */
  playedAt: string;
  players: PlayerResult[];
}

const WRITE_GAME = `
MERGE (g:Game {id: $id})
  ON CREATE SET g.scenario = $scenario,
                g.seed = $seed,
                g.turns = $turns,
                g.winner = $winner,
                g.playedAt = datetime($playedAt)
WITH g
UNWIND $players AS p
MERGE (pl:Player {id: p.player})
  ON CREATE SET pl.name = p.player
MERGE (pl)-[r:PLAYED]->(g)
  SET r.side = p.side,
      r.result = p.result,
      r.orders = p.orders,
      r.refused = p.refused,
      r.model = p.model,
      r.mode = p.mode,
      r.recalls = p.recalls,
      r.blocks = p.blocks,
      r.learned = p.learned
RETURN g.id AS id`;

/**
 * One row per player. `wins` counts results from that player's own side, so an
 * Axis victory is a win for the Axis player and a loss for the other one.
 */
const LEADERBOARD = `
MATCH (pl:Player)-[r:PLAYED]->(g:Game)
RETURN pl.id AS player,
       any(m IN collect(r.model) WHERE m IS NOT NULL AND m <> '') AS model_known,
       collect(DISTINCT r.model) AS models,
       collect(DISTINCT r.mode) AS modes,
       count(g) AS games,
       sum(CASE WHEN r.result = 'win' THEN 1 ELSE 0 END) AS wins,
       sum(CASE WHEN r.result = 'draw' THEN 1 ELSE 0 END) AS draws,
       sum(r.orders) AS orders,
       sum(r.refused) AS refused,
       sum(coalesce(r.recalls, 0)) AS recalls,
       sum(coalesce(r.blocks, 0)) AS blocks,
       sum(coalesce(r.learned, 0)) AS learned
ORDER BY wins DESC, games DESC, player`;

export interface LeaderRow {
  player: string;
  models: string[];
  modes: string[];
  games: number;
  wins: number;
  draws: number;
  orders: number;
  refused: number;
  recalls: number;
  blocks: number;
  learned: number;
}

export class League {
  readonly store: Store;

  constructor(store: Store) {
    this.store = store;
  }

  static open(path: string): League {
    return new League(Store.open(path));
  }

  record(game: GameResult): void {
    this.store.write(WRITE_GAME, {
      id: game.id,
      scenario: game.scenario,
      seed: game.seed,
      turns: game.turns,
      winner: game.winner,
      playedAt: game.playedAt,
      players: game.players.map((p) => ({
        player: p.player,
        side: p.side,
        result: p.result,
        orders: p.orders,
        refused: p.refused,
        model: p.model ?? null,
        mode: p.mode ?? null,
        recalls: p.recalls ?? 0,
        blocks: p.blocks ?? 0,
        learned: p.learned ?? 0,
      })),
    });
  }

  leaderboard(): LeaderRow[] {
    return this.store.all<LeaderRow>(LEADERBOARD);
  }

  close(): void {
    this.store.close();
  }
}

/** Result from one side's point of view. */
export function resultFor(side: Side, winner: Side | null): string {
  if (winner === null) return 'draw';
  return winner === side ? 'win' : 'loss';
}
