//! Round-robin tournaments: who plays whom, what has been played, and which
//! games may start next. Pure bookkeeping; `main.rs` launches the games.

use cna_engine::Side;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

/// How many games of one tournament run side by side. No player is ever in two
/// of them: a memory written by one game must be there for the player's next.
pub const PARALLEL_GAMES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameStatus {
    Next,
    Live,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entrant {
    pub id: String,
    pub name: String,
    pub model: String,
    /// Recall mode, or none for a player without memory.
    pub memory: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pairing {
    /// Indices into `Tournament::players`.
    pub axis: usize,
    pub allied: usize,
    pub status: GameStatus,
    #[serde(default)]
    pub game_id: Option<u64>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub winner: Option<Side>,
    #[serde(default)]
    pub axis_score: i64,
    #[serde(default)]
    pub allied_score: i64,
    #[serde(default)]
    pub turns: u64,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tournament {
    pub id: u64,
    pub name: String,
    pub created_ms: u64,
    pub both_sides: bool,
    pub keep_memory: bool,
    pub players: Vec<Entrant>,
    pub games: Vec<Pairing>,
}

/// Every pair once, or once per side. With one game per pair the sides
/// alternate, so no player is Axis in every game.
pub fn schedule(players: usize, both_sides: bool) -> Vec<Pairing> {
    let mut games = Vec::new();
    for axis in 0..players {
        for allied in 0..players {
            let plays = axis != allied && (both_sides || (axis < allied) == ((axis + allied) % 2 == 1));
            if plays {
                games.push(Pairing {
                    axis,
                    allied,
                    status: GameStatus::Next,
                    game_id: None,
                    file: None,
                    winner: None,
                    axis_score: 0,
                    allied_score: 0,
                    turns: 0,
                    error: None,
                });
            }
        }
    }
    games
}

impl Tournament {
    /// The next game that may start: a slot is free and both players are idle.
    pub fn next_game(&self) -> Option<usize> {
        let live: Vec<&Pairing> = self
            .games
            .iter()
            .filter(|game| game.status == GameStatus::Live)
            .collect();
        if live.len() >= PARALLEL_GAMES {
            return None;
        }
        let busy: HashSet<usize> = live.iter().flat_map(|game| [game.axis, game.allied]).collect();
        self.games.iter().position(|game| {
            game.status == GameStatus::Next
                && !busy.contains(&game.axis)
                && !busy.contains(&game.allied)
        })
    }

    pub fn finished(&self) -> bool {
        self.games
            .iter()
            .all(|game| matches!(game.status, GameStatus::Done | GameStatus::Failed))
    }

    /// The memory a player uses here. Starting empty gives it a fresh store for
    /// this tournament and leaves the one it already has untouched.
    pub fn memory_for(&self, memory: &str) -> String {
        if self.keep_memory {
            memory.to_string()
        } else {
            format!("{memory}-rr{}", self.id)
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let path = dir.join(format!("{}.json", self.id));
        let partial = dir.join(format!("{}.json.tmp", self.id));
        std::fs::write(&partial, text)?;
        std::fs::rename(partial, path)
    }
}

/// Tournaments saved by earlier runs, oldest first. A game that was live when
/// the server stopped has no record, so it goes back in the queue.
pub fn load_all(dir: &Path) -> Vec<Tournament> {
    let mut out: Vec<Tournament> = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str::<Tournament>(&text).map_err(|e| e.to_string()));
        match parsed {
            Ok(mut tournament) => {
                for game in &mut tournament.games {
                    if game.status == GameStatus::Live {
                        game.status = GameStatus::Next;
                        game.game_id = None;
                    }
                }
                out.push(tournament);
            }
            Err(error) => eprintln!("skipping tournament {}: {error}", path.display()),
        }
    }
    out.sort_by_key(|tournament| tournament.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tournament(players: usize, both_sides: bool) -> Tournament {
        Tournament {
            id: 4,
            name: "Round robin 4".into(),
            created_ms: 0,
            both_sides,
            keep_memory: false,
            players: Vec::new(),
            games: schedule(players, both_sides),
        }
    }

    #[test]
    fn every_pair_meets_once_or_once_per_side() {
        assert_eq!(schedule(8, true).len(), 56);
        let single = schedule(5, false);
        assert_eq!(single.len(), 10);
        let pairs: HashSet<(usize, usize)> = single
            .iter()
            .map(|game| (game.axis.min(game.allied), game.axis.max(game.allied)))
            .collect();
        assert_eq!(pairs.len(), 10);
        for player in 0..5 {
            assert_eq!(single.iter().filter(|game| game.axis == player).count(), 2);
        }
    }

    #[test]
    fn no_player_is_in_two_live_games() {
        let mut t = tournament(8, true);
        while let Some(index) = t.next_game() {
            t.games[index].status = GameStatus::Live;
        }
        let live: Vec<usize> = t
            .games
            .iter()
            .filter(|game| game.status == GameStatus::Live)
            .flat_map(|game| [game.axis, game.allied])
            .collect();
        assert_eq!(live.len(), PARALLEL_GAMES * 2);
        assert_eq!(live.iter().collect::<HashSet<_>>().len(), live.len());
    }

    #[test]
    fn starting_empty_uses_a_separate_memory() {
        let mut t = tournament(2, true);
        assert_eq!(t.memory_for("ada"), "ada-rr4");
        t.keep_memory = true;
        assert_eq!(t.memory_for("ada"), "ada");
    }

    #[test]
    fn an_interrupted_game_is_queued_again() {
        let dir = std::env::temp_dir().join(format!("cna-tournament-{}", std::process::id()));
        let mut t = tournament(2, true);
        t.games[0].status = GameStatus::Live;
        t.games[0].game_id = Some(9);
        t.save(&dir).unwrap();
        let loaded = load_all(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].games[0].status, GameStatus::Next);
        assert_eq!(loaded[0].games[0].game_id, None);
        assert!(!loaded[0].finished());
    }
}
