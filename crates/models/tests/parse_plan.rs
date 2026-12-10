//! The plan parser meets models that have not read the schema closely. A
//! refusal from the engine is a rules problem worth measuring; a plan the parser
//! could not read is a schema problem, and those two must not be confused.

use cna_engine::Action;
use cna_models::parse_plan;

#[test]
fn the_documented_shape_still_parses() {
    let plan = parse_plan(r#"[{"type":"move","unit":3,"path":[{"q":1,"r":2},{"q":2,"r":2}]},{"type":"endTurn"}]"#)
        .expect("canonical plan");
    assert_eq!(plan.len(), 2);
    assert!(matches!(&plan[0], Action::Move { unit, path } if *unit == 3 && path.len() == 2));
    assert!(matches!(plan[1], Action::EndTurn));
}

#[test]
fn action_names_type_and_to_names_a_one_step_path() {
    let plan = parse_plan(r#"[{"action":"move","unit":7,"to":{"q":4,"r":5}},{"action":"end_turn"}]"#)
        .expect("alias plan");
    match &plan[0] {
        Action::Move { unit, path } => {
            assert_eq!(*unit, 7u16 as cna_engine::UnitId);
            assert_eq!(path.len(), 1, "a bare destination is a one-step path");
            assert_eq!((path[0].q, path[0].r), (4, 5));
        }
        other => panic!("expected a move, got {other:?}"),
    }
    assert!(matches!(plan[1], Action::EndTurn));
}

#[test]
fn a_plan_wrapped_in_an_actions_key_is_unwrapped() {
    let plan = parse_plan(r#"{"actions":[{"type":"move","unit":1,"path":[{"q":0,"r":0}]},{"type":"endTurn"}]}"#)
        .expect("wrapped plan");
    assert_eq!(plan.len(), 2);
}

#[test]
fn hexes_may_be_written_as_text_or_pairs() {
    let plan = parse_plan(
        r#"[{"type":"move","unit":2,"path":["10,4","11,4"]},{"type":"attack","attacker":5,"target":9},{"type":"endTurn"}]"#,
    )
    .expect("text hexes");
    match &plan[0] {
        Action::Move { path, .. } => {
            assert_eq!((path[1].q, path[1].r), (11, 4));
        }
        other => panic!("expected a move, got {other:?}"),
    }
    assert!(matches!(&plan[1], Action::Attack { attacker: 5, target: 9, .. }));
}

#[test]
fn a_victim_is_a_target_and_a_recon_squadron_is_a_unit() {
    let plan = parse_plan(
        r#"[{"type":"attack","attacker":4,"victim":8},{"type":"recon","unit":6,"target":"3,3"},{"type":"endTurn"}]"#,
    )
    .expect("victim and recon aliases");
    assert!(matches!(&plan[0], Action::Attack { attacker: 4, target: 8, .. }));
    match &plan[1] {
        Action::AirRecon { squadron, target } => {
            assert_eq!(*squadron, 6);
            assert_eq!((target.q, target.r), (3, 3));
        }
        other => panic!("expected a recon, got {other:?}"),
    }
}

#[test]
fn prose_around_the_array_is_still_tolerated() {
    let plan = parse_plan(
        "Here is my plan for the week:\n```json\n[{\"type\":\"pass\"},{\"type\":\"endTurn\"}]\n```\nGood luck.",
    )
    .expect("fenced plan");
    assert_eq!(plan.len(), 2);
}

#[test]
fn an_empty_plan_is_an_error_not_an_empty_turn() {
    // The harness asks again rather than recording a turn that never happened.
    assert!(parse_plan("[]").is_err());
    assert!(parse_plan("I cannot help with that.").is_err());
}

#[test]
fn a_plan_is_a_standing_intent_with_a_hex_goal() {
    let plan = parse_plan(
        r#"[{"type":"plan","unit":3,"goal":"33,89","note":"1st Armoured: Sidi Barrani, then hold"}]"#,
    )
    .expect("plan");
    match &plan[0] {
        Action::SetPlan { unit, goal, note } => {
            assert_eq!(*unit, 3);
            assert_eq!(goal.q, 33);
            assert_eq!(goal.r, 89);
            assert_eq!(note.as_deref(), Some("1st Armoured: Sidi Barrani, then hold"));
        }
        other => panic!("expected a plan, got {other:?}"),
    }
    // `to` is accepted for the goal, as it is for a move.
    let plan = parse_plan(r#"[{"type":"plan","unit":3,"to":[33,89]}]"#).expect("plan via to");
    assert!(matches!(&plan[0], Action::SetPlan { goal, .. } if goal.q == 33 && goal.r == 89));
}
