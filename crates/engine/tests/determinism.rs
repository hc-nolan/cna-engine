//! Determinism is the benchmark's core promise: the same seed must produce the
//! same game — and, for a memory layer or a prompt cache to be meaningful, the
//! same *bytes* shown to a player.

use cna_engine::{default_scenario, GameState, Side};

fn observation_json(seed: u64, side: Side) -> String {
    let mut scenario = default_scenario();
    scenario.turn_horizon = 1;
    let state = GameState::new(scenario, seed);
    serde_json::to_string(&state.observation(side)).expect("observation serializes")
}

fn first_difference(a: &str, b: &str) -> String {
    let (mut ai, mut bi) = (0usize, 0usize);
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    while ai < ab.len() && bi < bb.len() && ab[ai] == bb[bi] {
        ai += 1;
        bi += 1;
    }
    let start_a = ai.saturating_sub(60);
    let start_b = bi.saturating_sub(60);
    format!(
        "at byte {ai}:\n  a: …{}\n  b: …{}",
        &a[start_a..(ai + 60).min(a.len())],
        &b[start_b..(bi + 60).min(b.len())]
    )
}

#[test]
fn observation_json_is_identical_for_identical_games() {
    for side in [Side::Allied, Side::Axis] {
        let a = observation_json(11, side);
        let b = observation_json(11, side);
        assert_eq!(
            a,
            b,
            "observation for {side:?} is not reproducible: {}",
            first_difference(&a, &b)
        );
    }
}

#[test]
fn observation_json_differs_by_side() {
    // Sanity: the two players really do see different things, so the test above
    // is not passing because the observation is empty.
    let allied = observation_json(11, Side::Allied);
    let axis = observation_json(11, Side::Axis);
    assert_ne!(allied, axis);
    assert!(allied.len() > 500, "observation looks empty: {allied}");
}
