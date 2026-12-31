//! Published order-of-battle ratings, aggregated from the named-counter roster.
//!
//! The engine fields one counter per formation, while `data/elements.tsv` holds
//! the published order of battle as one row per named counter (an element). A
//! formation counter's ratings are therefore built from its elements by
//! one rule, applied to both sides:
//!
//! * `strength` = total TOE points of the selected rows, summed across weapon
//!   components (`—` and `?` contribute nothing).
//! * `raw_off` / `raw_def` = total raw close-assault points, `sum(TOE ×
//!   published Assault off/def)`. Combat divides raw by 10 for actual strength
//!   (§11.3) and scales the totals by surviving TOE after losses.
//! * `aa` = total flak-capable anti-aircraft points, `TOE × AA` without dividing
//!   by ten (§3.5 / ob-map.md). Tank, infantry, recce and HQ AA fires only at
//!   fighters/strafe/dive-bombers, so it is not counted against bombing; the
//!   remaining flak is scaled by surviving TOE.
//! * `morale` = TOE-weighted average of the rows' basic morale, rounded half
//!   away from zero.
//!
//! `data/scenarios/<id>.tsv` lists the elements in each counter of a scenario,
//! as it is deployed or arrives. An element listed again by a later counter
//! leaves the earlier one when that counter lands, honouring withdrawals. A
//! ground counter with no element takes a peer average of the same
//! side/size/type so it stays on the TOE scale (air counters keep their
//! aircraft-count placeholder).
//! Parenthesised restricted ratings (`(n)`) are counted at their printed value;
//! the §4.46a ammo-dependent restriction is not modelled.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const ELEMENTS: &str = include_str!("../data/elements.tsv");
macro_rules! scenario_files {
    ($($id:literal),* $(,)?) => {
        [$(($id, include_str!(concat!("../data/scenarios/", $id, ".tsv")))),*]
    };
}

const SCENARIOS: [(&str, &str); 10] = scenario_files!(
    "compass",
    "graziani",
    "compass-full",
    "desert-fox",
    "crusader",
    "last-chance",
    "long-retreat",
    "campaign",
    "campaign-rommel",
    "el-alamein",
);
const FUEL_RATES: &str = include_str!("../data/fuel-rates.tsv");

/// Ratings carried by an engine counter, at its full strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rating {
    pub strength: u8,
    pub morale: i8,
    pub aa: u8,
    /// Raw close-assault points, attacking: sum(TOE × published Assault off).
    pub raw_off: u16,
    /// Raw close-assault points, defending: sum(TOE × published Assault def).
    pub raw_def: u16,
    /// §49.13: Fuel Points burned per 5 CP by the whole counter at full
    /// strength — sum(TOE × weapon fuel rate).
    pub fuel_rate: u16,
    /// §50.14: Ammunition Points for the whole counter to close assault once.
    pub ammo_rate: u16,
    /// TOE points of infantry type.
    pub infantry_toe: u8,
    /// Infantry battalions and companies (§52.41), one per roster row.
    pub battalions: u8,
    /// HQ and engineer TOE points (§51.13).
    pub hq_toe: u8,
    /// Raw barrage points at full strength: sum(TOE × published Barrage).
    pub raw_barrage: u16,
    /// Non-gun battalion-equivalents (§10.34), one per roster row.
    pub line_battalions: u8,
}

#[derive(Clone, Debug)]
struct Row {
    name: String,
    toe: u32,
    raw_off: u32,
    raw_def: u32,
    aa: u32,
    fuel_rate: u32,
    ammo_rate: u32,
    infantry_toe: u32,
    battalions: u32,
    hq_toe: u32,
    raw_barrage: u32,
    line_battalions: u32,
    morale: Option<i32>,
}

#[derive(Default)]
struct Table {
    rows: Vec<Row>,
    by_name: HashMap<String, usize>,
}

static TABLE: OnceLock<Table> = OnceLock::new();

fn table() -> &'static Table {
    TABLE.get_or_init(build)
}

/// One deployment or arrival of a scenario counter.
#[derive(Clone)]
struct Occurrence {
    turn: u32,
    side: crate::Side,
    name: String,
    organization: crate::unit::Organization,
    kind: crate::UnitType,
    is_unit: bool,
    index: usize,
}

#[derive(Clone)]
struct ActiveState {
    side: crate::Side,
    name: String,
    held: HashSet<String>,
}

struct Simulation {
    ratings: Vec<Option<Rating>>,
    splits: Vec<crate::campaign::ObSplit>,
    #[allow(dead_code)]
    snapshots: Vec<Vec<(crate::Side, String, Vec<String>)>>,
}

fn collect_occurrences(scenario: &crate::Scenario) -> Vec<Occurrence> {
    let mut out = Vec::new();
    for (index, spec) in scenario.units.iter().enumerate() {
        out.push(Occurrence {
            turn: 1,
            side: spec.side,
            name: spec.name.clone(),
            organization: spec.organization,
            kind: spec.kind,
            is_unit: true,
            index,
        });
    }
    for (index, (turn, spec)) in scenario.reinforcements.iter().enumerate() {
        out.push(Occurrence {
            turn: *turn,
            side: spec.side,
            name: spec.name.clone(),
            organization: spec.organization,
            kind: spec.kind,
            is_unit: false,
            index,
        });
    }
    out
}

/// The elements of one counter at one deployment or arrival.
type Listing = HashMap<(u32, crate::Side, String), Vec<Row>>;

/// Read a scenario file: arrival turn, side, counter, element, TOE.
fn listing(id: &str) -> Listing {
    let text = SCENARIOS
        .iter()
        .find(|(name, _)| *name == id)
        .unwrap_or_else(|| panic!("no scenario file for {id:?}"))
        .1;
    let t = table();
    let mut out = Listing::new();
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let cells: Vec<&str> = line.split('\t').collect();
        let [turn, side, counter, element, toe] = cells[..] else {
            panic!("{id}: bad line {line:?}");
        };
        let turn = turn.parse().unwrap_or_else(|_| panic!("{id}: bad turn {line:?}"));
        let side = match side {
            "Axis" => crate::Side::Axis,
            "Allied" => crate::Side::Allied,
            _ => panic!("{id}: bad side {line:?}"),
        };
        let rows = out.entry((turn, side, counter.to_string())).or_default();
        if element.is_empty() {
            continue;
        }
        let &index = t
            .by_name
            .get(element)
            .unwrap_or_else(|| panic!("{id}: unknown element {element:?}"));
        let mut row = t.rows[index].clone();
        if !toe.is_empty() {
            if toe.contains('×') {
                reequip(&mut row, toe);
            } else {
                let toe = toe.parse().unwrap_or_else(|_| panic!("{id}: bad TOE {line:?}"));
                reduce(&mut row, toe);
            }
        }
        rows.push(row);
    }
    out
}

/// Field an element below its full strength, scaling what it fights with.
fn reduce(row: &mut Row, toe: u32) {
    let full = row.toe.max(1);
    let scale = |v: u32| (v * toe + full / 2) / full;
    row.raw_off = scale(row.raw_off);
    row.raw_def = scale(row.raw_def);
    row.raw_barrage = scale(row.raw_barrage);
    row.aa = scale(row.aa);
    row.fuel_rate = scale(row.fuel_rate);
    row.ammo_rate = scale(row.ammo_rate);
    row.infantry_toe = scale(row.infantry_toe);
    row.hq_toe = scale(row.hq_toe);
    row.toe = toe;
}

/// Give a tank element the mix a scenario prints (§62.32 and so on), written as
/// `4 × Crusader I; 3 × A13`.
fn reequip(row: &mut Row, mix: &str) {
    let counts = numbers(mix);
    let ratings: Vec<(u32, u32)> = mix
        .split(';')
        .map(|part| {
            let name = weapon_name(part);
            *tank_ratings()
                .get(name)
                .unwrap_or_else(|| panic!("no ratings for tank {name:?}"))
        })
        .collect();
    let (off, def): (Vec<u32>, Vec<u32>) = ratings.into_iter().unzip();
    row.toe = counts.iter().sum();
    row.raw_off = dot(&counts, &off);
    row.raw_def = dot(&counts, &def);
    row.fuel_rate = fuel_rate(&counts, mix);
    row.ammo_rate = row.toe * 2; // §50.2: Armor-class
}

/// Close-assault ratings of each tank, as the element file rates it.
fn tank_ratings() -> &'static HashMap<String, (u32, u32)> {
    static RATINGS: OnceLock<HashMap<String, (u32, u32)>> = OnceLock::new();
    RATINGS.get_or_init(|| {
        let mut out = HashMap::new();
        let (header, lines) = element_cells(ELEMENTS);
        let column = |name: &str| header.iter().position(|h| h == name).expect("column");
        let (kind, weapons) = (column("Type"), column("Weapon components"));
        let (off, def) = (column("Assault off"), column("Assault def"));
        for cells in lines.filter(|c| c[kind] == "Tank") {
            let (off, def) = (numbers(&cells[off]), numbers(&cells[def]));
            for (i, part) in cells[weapons].split(';').enumerate() {
                let at = |v: &[u32]| v.get(i).or(v.first()).copied().unwrap_or(0);
                let rating = (at(&off), at(&def));
                if rating != (0, 0) {
                    out.entry(weapon_name(part).to_string()).or_insert(rating);
                }
            }
        }
        out
    })
}

/// Rate every counter in a scenario from the elements its file lists. Counters
/// with no element take a peer average; air counters keep their aircraft-count
/// placeholder.
pub fn apply_scenario(scenario: &mut crate::Scenario) {
    let occurrences = collect_occurrences(scenario);
    let listed = listing(&scenario.id);
    let sim = simulate(&occurrences, &listed, &scenario.rules.withdrawals);

    for (occ, rating) in occurrences.iter().zip(sim.ratings.iter()) {
        if let Some(r) = rating {
            let spec = if occ.is_unit {
                &mut scenario.units[occ.index]
            } else {
                &mut scenario.reinforcements[occ.index].1
            };
            apply_rating(spec, *r);
        }
    }
    scenario.rules.ob_splits.extend(sim.splits);
    scenario.rules.ob_splits.sort_by_key(|s| s.turn);

    let resolved: Vec<(crate::Side, crate::unit::Organization, crate::UnitType, Rating)> =
        occurrences
            .iter()
            .zip(sim.ratings.iter())
            .filter_map(|(occ, rating)| {
                rating.map(|r| (occ.side, occ.organization, occ.kind, r))
            })
            .collect();
    for (occ, rating) in occurrences.iter().zip(sim.ratings.iter()) {
        if rating.is_some() || occ.kind == crate::UnitType::Air {
            continue;
        }
        if let Some(r) = estimate_fallback(occ.side, occ.organization, occ.kind, &resolved) {
            let spec = if occ.is_unit {
                &mut scenario.units[occ.index]
            } else {
                &mut scenario.reinforcements[occ.index].1
            };
            apply_rating(spec, r);
        }
    }
}

fn simulate(
    occurrences: &[Occurrence],
    listed: &Listing,
    withdrawals: &[crate::campaign::Withdrawal],
) -> Simulation {
    let mut by_turn: std::collections::BTreeMap<u32, Vec<usize>> = Default::default();
    for (index, occ) in occurrences.iter().enumerate() {
        by_turn.entry(occ.turn).or_default().push(index);
    }
    let max_turn = occurrences
        .iter()
        .map(|o| o.turn)
        .chain(withdrawals.iter().map(|w| w.turn))
        .max()
        .unwrap_or(1);

    let mut ratings: Vec<Option<Rating>> = vec![None; occurrences.len()];
    let mut splits = Vec::new();
    let mut snapshots = Vec::new();
    let mut active: Vec<ActiveState> = Vec::new();

    for turn in 1..=max_turn {
        for w in withdrawals.iter().filter(|w| w.turn == turn) {
            if let Some(pos) = active
                .iter()
                .position(|a| a.side == w.side && a.name == w.name)
            {
                active.remove(pos);
            }
        }

        let indices = by_turn.remove(&turn).unwrap_or_default();
        for &idx in &indices {
            let occ = &occurrences[idx];
            let rows: &[Row] = listed
                .get(&(occ.turn, occ.side, occ.name.clone()))
                .map_or(&[], Vec::as_slice);
            let own: HashSet<String> = rows.iter().map(|r| r.name.clone()).collect();
            // An element held by a counter already on the map moves to this one.
            for peer in active.iter_mut().filter(|p| p.side == occ.side) {
                let moved: Vec<Row> = rows
                    .iter()
                    .filter(|r| peer.held.remove(&r.name))
                    .cloned()
                    .collect();
                if let Some(contribution) = aggregate(&moved) {
                    if contribution.strength != 0
                        || contribution.raw_off != 0
                        || contribution.raw_def != 0
                        || contribution.aa != 0
                    {
                        splits.push(crate::campaign::ObSplit {
                            turn,
                            side: occ.side,
                            parent: peer.name.clone(),
                            child: occ.name.clone(),
                            strength: contribution.strength,
                            aa: contribution.aa,
                            raw_off: contribution.raw_off,
                            raw_def: contribution.raw_def,
                            raw_barrage: contribution.raw_barrage,
                            line_battalions: contribution.line_battalions,
                            fuel_rate: contribution.fuel_rate,
                        });
                    }
                }
            }
            ratings[idx] = aggregate(rows);
            active.push(ActiveState {
                side: occ.side,
                name: occ.name.clone(),
                held: own,
            });
        }

        snapshots.push(
            active
                .iter()
                .map(|a| {
                    let mut rows: Vec<String> = a.held.iter().cloned().collect();
                    rows.sort_unstable();
                    (a.side, a.name.clone(), rows)
                })
                .collect(),
        );
    }

    Simulation {
        ratings,
        splits,
        snapshots,
    }
}

fn apply_rating(spec: &mut crate::scenario::UnitSpec, r: Rating) {
    spec.strength = r.strength;
    spec.morale = r.morale;
    spec.aa = r.aa;
    spec.raw_off = r.raw_off;
    spec.raw_def = r.raw_def;
    spec.fuel_rate = r.fuel_rate;
    spec.ammo_rate = r.ammo_rate;
    spec.infantry_toe = r.infantry_toe;
    spec.battalions = r.battalions;
    spec.hq_toe = r.hq_toe;
    spec.raw_barrage = r.raw_barrage;
    spec.line_battalions = r.line_battalions;
}

fn estimate_fallback(
    side: crate::Side,
    organization: crate::unit::Organization,
    kind: crate::UnitType,
    pool: &[(crate::Side, crate::unit::Organization, crate::UnitType, Rating)],
) -> Option<Rating> {
    let pick = |filter: &dyn Fn(&(crate::Side, crate::unit::Organization, crate::UnitType, Rating)) -> bool| {
        let rows: Vec<Rating> = pool.iter().filter(|p| filter(p)).map(|p| p.3).collect();
        mean_rating(&rows)
    };
    pick(&|p| p.0 == side && p.1 == organization && p.2 == kind)
        .or_else(|| pick(&|p| p.0 == side && p.2 == kind))
        .or_else(|| pick(&|p| p.1 == organization && p.2 == kind))
        .or_else(|| pick(&|p| p.0 == side))
        .or_else(|| pick(&|_| true))
}

fn mean_rating(rows: &[Rating]) -> Option<Rating> {
    if rows.is_empty() {
        return None;
    }
    let n = rows.len() as i64;
    let sum_strength: i64 = rows.iter().map(|r| i64::from(r.strength)).sum();
    let sum_morale: i64 = rows.iter().map(|r| i64::from(r.morale)).sum();
    let sum_aa: i64 = rows.iter().map(|r| i64::from(r.aa)).sum();
    let sum_fuel: i64 = rows.iter().map(|r| i64::from(r.fuel_rate)).sum();
    let sum_off: i64 = rows.iter().map(|r| i64::from(r.raw_off)).sum();
    let sum_def: i64 = rows.iter().map(|r| i64::from(r.raw_def)).sum();
    let mean = |value: fn(&Rating) -> u16| {
        round_div(rows.iter().map(|r| i64::from(value(r))).sum(), n).clamp(0, i64::from(u16::MAX)) as u16
    };
    Some(Rating {
        strength: round_div(sum_strength, n).clamp(1, i64::from(u8::MAX)) as u8,
        morale: round_div(sum_morale, n) as i8,
        aa: round_div(sum_aa, n).clamp(0, i64::from(u8::MAX)) as u8,
        raw_off: round_div(sum_off, n).clamp(0, i64::from(u16::MAX)) as u16,
        raw_def: round_div(sum_def, n).clamp(0, i64::from(u16::MAX)) as u16,
        fuel_rate: round_div(sum_fuel, n).clamp(0, i64::from(u16::MAX)) as u16,
        ammo_rate: mean(|r| r.ammo_rate),
        infantry_toe: mean(|r| r.infantry_toe.into()) as u8,
        battalions: mean(|r| r.battalions.into()) as u8,
        hq_toe: mean(|r| r.hq_toe.into()) as u8,
        raw_barrage: mean(|r| r.raw_barrage),
        line_battalions: mean(|r| r.line_battalions.into()) as u8,
    })
}

fn build() -> Table {
    let mut table = Table::default();
    parse_elements(ELEMENTS, &mut table);
    table
}

/// The header line and the data lines of `elements.tsv`, split into cells.
fn element_cells(text: &str) -> (Vec<String>, impl Iterator<Item = Vec<String>> + '_) {
    let split = |line: &str| line.split('\t').map(str::to_string).collect::<Vec<_>>();
    let mut lines = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
    let header = split(lines.next().expect("elements.tsv header"));
    (header, lines.map(split))
}

fn parse_elements(text: &str, table: &mut Table) {
    let (header, lines) = element_cells(text);
    for cells in lines {
        assert_eq!(cells.len(), header.len(), "element row {cells:?}");
        let row = make_row(&header, &cells).expect("element row");
        let idx = table.rows.len();
        if table.by_name.insert(row.name.clone(), idx).is_some() {
            panic!("duplicate element {:?}", row.name);
        }
        table.rows.push(row);
    }
}

fn make_row(header: &[String], cells: &[String]) -> Option<Row> {
    let get = |name: &str| -> &str {
        header
            .iter()
            .position(|h| h == name)
            .and_then(|i| cells.get(i))
            .map(String::as_str)
            .unwrap_or("")
    };
    let toe_vec = numbers(get("TOE"));
    let off_vec = numbers(get("Assault off"));
    let def_vec = numbers(get("Assault def"));
    let aa_vec = numbers(get("AA"));
    let kind = get("Type");
    let weapons = get("Weapon components");
    Some(Row {
        name: get("Unit").to_string(),
        toe: toe_vec.iter().sum(),
        raw_off: dot(&toe_vec, &off_vec),
        raw_def: dot(&toe_vec, &def_vec),
        // Tank/infantry/recce/HQ AA only fires at fighters, strafing and
        // dive-bombers; the engine's bombing mission sees flak-capable rows.
        aa: if kind.contains("AA") || kind == "Artillery" {
            dot(&toe_vec, &aa_vec)
        } else {
            0
        },
        fuel_rate: fuel_rate(&toe_vec, weapons),
        ammo_rate: assault_ammo(kind, &toe_vec, &numbers(get("Barrage")), &numbers(get("Armor"))),
        infantry_toe: if is_infantry(kind) { toe_vec.iter().sum() } else { 0 },
        battalions: u32::from(is_infantry(kind)),
        hq_toe: if is_hq_or_engineer(kind) { toe_vec.iter().sum() } else { 0 },
        raw_barrage: dot(&toe_vec, &numbers(get("Barrage"))),
        line_battalions: u32::from(is_line_battalion(kind)),
        morale: parse_morale(get("Morale basic")),
    })
}

/// Parse semicolon-separated numeric cells. A printed `—` or `?` contributes
/// zero; parentheses around a value are restricted-rating marks, not values to
/// change, and `2 (overstrength)` reads as 2.
fn numbers(cell: &str) -> Vec<u32> {
    cell.split(';')
        .map(|part| {
            let p = part.replace('−', "-").replace(['(', ')'], " ");
            let p = p.trim();
            let mut digits = String::new();
            for (i, c) in p.chars().enumerate() {
                if c.is_ascii_digit() {
                    digits.push(c);
                } else if digits.is_empty() && (c.is_whitespace() || (i == 0 && c == '-')) {
                    continue;
                } else {
                    break;
                }
            }
            digits.parse::<u32>().unwrap_or(0)
        })
        .collect()
}

fn weapon_rates() -> &'static HashMap<&'static str, u32> {
    static RATES: OnceLock<HashMap<&'static str, u32>> = OnceLock::new();
    RATES.get_or_init(|| {
        FUEL_RATES
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.rsplit_once('\t'))
            .map(|(name, rate)| (name, rate.parse().expect("fuel rate")))
            .collect()
    })
}

/// Weapon name without its leading `N ×` count.
fn weapon_name(part: &str) -> &str {
    part.trim()
        .split_once('×')
        .map_or(part, |(_, name)| name)
        .trim()
}

fn fuel_rate(toe: &[u32], weapons: &str) -> u32 {
    let names: Vec<&str> = weapons.split(';').map(weapon_name).collect();
    let rates: Vec<u32> = names
        .iter()
        .map(|n| weapon_rates().get(n).copied().unwrap_or(0))
        .collect();
    dot(toe, &rates)
}

fn is_infantry(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    ["infantry", "panzergrenadier", "mg", "heavy weapons", "support company", "camel"]
        .iter()
        .any(|word| kind.contains(word))
}

/// §10.34: battalion-equivalents that are not guns. HQs and companies have no
/// stacking points (§9.4).
fn is_line_battalion(kind: &str) -> bool {
    let lower = kind.to_ascii_lowercase();
    kind != "HQ"
        && !["artillery", "company"].iter().any(|word| lower.contains(word))
        && !["AT", "Anti-tank", "AA", "Light AA", "Heavy AA"].contains(&kind)
}

/// §50.2: Ammunition Points to close assault once. Armor-class, Gun-class,
/// machinegun and heavy-weapons TOE points use 2, all other infantry 1 (errata).
/// Classes are §3.22's. A weapon component with a barrage rating is a gun
/// whatever counter it is in; armor protection makes only an HQ or Recce unit
/// Armor-class, and infantry-type units stay Infantry-class with it.
fn assault_ammo(kind: &str, toe: &[u32], barrage: &[u32], armor: &[u32]) -> u32 {
    let weapon_unit = ["Tank", "Artillery", "AA", "AT", "Anti-tank", "MG", "Heavy", "Support"]
        .iter()
        .any(|word| kind.contains(word));
    let armored = matches!(kind, "HQ" | "Recce");
    let rated = |v: &[u32], i: usize| v.get(i).or(v.first()).is_some_and(|&x| x > 0);
    toe.iter()
        .enumerate()
        .map(|(i, &points)| {
            let heavy = weapon_unit || rated(barrage, i) || (armored && rated(armor, i));
            points * if heavy { 2 } else { 1 }
        })
        .sum()
}

fn is_hq_or_engineer(kind: &str) -> bool {
    kind == "HQ" || kind.to_ascii_lowercase().contains("engineer")
}

fn parse_morale(cell: &str) -> Option<i32> {
    let t = cell.trim().replace('−', "-");
    t.parse::<i32>().ok()
}

fn dot(toe: &[u32], rating: &[u32]) -> u32 {
    if toe.is_empty() || rating.is_empty() {
        return 0;
    }
    debug_assert!(
        toe.len() == rating.len() || rating.len() == 1 || toe.len() == 1,
        "mismatched OB rating vectors: TOE {toe:?} rating {rating:?}"
    );
    match (toe.len(), rating.len()) {
        (t, r) if t == r => toe.iter().zip(rating).map(|(a, b)| a * b).sum(),
        (_, 1) => toe.iter().sum::<u32>() * rating[0],
        (1, _) => toe[0] * rating.iter().sum::<u32>(),
        (t, r) => {
            let n = t.min(r);
            (0..n).map(|i| toe[i] * rating[i]).sum()
        }
    }
}

fn aggregate(rows: &[Row]) -> Option<Rating> {
    let mut strength: u32 = 0;
    let mut raw_off: u32 = 0;
    let mut raw_def: u32 = 0;
    let mut aa: u32 = 0;
    let mut fuel_rate: u32 = 0;
    let mut ammo_rate: u32 = 0;
    let mut infantry_toe: u32 = 0;
    let mut battalions: u32 = 0;
    let mut hq_toe: u32 = 0;
    let mut raw_barrage: u32 = 0;
    let mut line_battalions: u32 = 0;
    let mut morale_sum: i64 = 0;
    let mut morale_weight: i64 = 0;

    for row in rows {
        strength += row.toe;
        raw_off += row.raw_off;
        raw_def += row.raw_def;
        aa += row.aa;
        fuel_rate += row.fuel_rate;
        ammo_rate += row.ammo_rate;
        infantry_toe += row.infantry_toe;
        battalions += row.battalions;
        hq_toe += row.hq_toe;
        raw_barrage += row.raw_barrage;
        line_battalions += row.line_battalions;
        if let Some(m) = row.morale {
            if row.toe > 0 {
                let w = i64::from(row.toe);
                morale_sum += i64::from(m) * w;
                morale_weight += w;
            }
        }
    }

    if strength == 0 || morale_weight == 0 {
        return None;
    }
    Some(Rating {
        strength: strength.min(u32::from(u8::MAX)) as u8,
        morale: round_div(morale_sum, morale_weight) as i8,
        aa: aa.min(u32::from(u8::MAX)) as u8,
        raw_off: raw_off.min(u32::from(u16::MAX)) as u16,
        raw_def: raw_def.min(u32::from(u16::MAX)) as u16,
        fuel_rate: fuel_rate.min(u32::from(u16::MAX)) as u16,
        ammo_rate: ammo_rate.min(u32::from(u16::MAX)) as u16,
        infantry_toe: infantry_toe.min(u32::from(u8::MAX)) as u8,
        battalions: battalions.min(u32::from(u8::MAX)) as u8,
        hq_toe: hq_toe.min(u32::from(u8::MAX)) as u8,
        raw_barrage: raw_barrage.min(u32::from(u16::MAX)) as u16,
        line_battalions: line_battalions.min(u32::from(u8::MAX)) as u8,
    })
}

/// Round `numerator / denominator` to nearest integer, halves away from zero.
fn round_div(n: i64, d: i64) -> i64 {
    if d == 0 {
        return 0;
    }
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 {
        (2 * n + d) / (2 * d)
    } else {
        -((2 * -n + d) / (2 * d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter's rating where a scenario fields it most nearly whole.
    fn formation(name: &str) -> Option<Rating> {
        SCENARIOS
            .iter()
            .flat_map(|(id, _)| listing(id))
            .filter(|((_, _, counter), _)| counter == name)
            .filter_map(|(_, rows)| aggregate(&rows))
            .max_by_key(|r| r.strength)
    }

    #[test]
    fn every_listed_counter_with_elements_is_rated() {
        for (id, _) in SCENARIOS {
            for ((turn, _, counter), rows) in listing(id) {
                assert!(
                    rows.is_empty() || aggregate(&rows).is_some(),
                    "{id} turn {turn}: {counter} has no usable TOE/morale"
                );
            }
        }
    }

    #[test]
    fn every_element_weapon_has_a_fuel_rate() {
        let (header, lines) = element_cells(ELEMENTS);
        let column = header.iter().position(|h| h == "Weapon components").unwrap();
        for cells in lines {
            // An empty cell or a dash: the source names no weapon.
            for part in cells[column].split(';').filter(|p| !p.is_empty()) {
                let name = weapon_name(part);
                assert!(weapon_rates().contains_key(name), "no fuel rate for {name:?}");
            }
        }
    }

    #[test]
    fn close_assault_ammunition_follows_the_unit_class() {
        let rate = |name: &str| table().rows[table().by_name[name]].ammo_rate;
        // 7 infantry at 1 and their own gun at 2.
        assert_eq!(rate("I Bn (Kroh)"), 9);
        // An armor rating does not take infantry out of Infantry-class.
        assert_eq!(rate("5th Bersaglieri Mitrg Bn"), 7);
        // Heavy weapons stay at 2.
        assert_eq!(rate("101st Heavy Wpns Bn"), 8);
    }

    #[test]
    fn published_formation_ratings_are_aggregated_from_the_rosters() {
        let seventh = formation("7th Armoured Division").expect("7th Armoured Division");
        assert_eq!(
            seventh,
            Rating {
                strength: 67,
                morale: 2,
                aa: 0,
                raw_off: 125,
                raw_def: 143,
                fuel_rate: 64,
                ammo_rate: 121,
                infantry_toe: 12,
                battalions: 2,
                hq_toe: 3,
                raw_barrage: 48,
                line_battalions: 7,
            }
        );
        let fourth_indian = formation("4th Indian Division").expect("4th Indian Division");
        assert_eq!(fourth_indian.strength, 80);
        assert_eq!(fourth_indian.morale, 1);
        assert_eq!(fourth_indian.aa, 0);
        assert_eq!((fourth_indian.raw_off, fourth_indian.raw_def), (76, 144));

        let ariete = formation("132nd Ariete Division").expect("Ariete");
        assert_eq!(ariete.strength, 71);
        assert_eq!(ariete.morale, 1);
    }

    #[test]
    fn a_brigade_is_built_from_its_own_slice_not_the_whole_division() {
        let brigade = formation("7th Armoured Bde").expect("7th Armoured Bde");
        let division = formation("7th Armoured Division").expect("7th Armoured Division");
        assert!(brigade.strength < division.strength);
        assert_eq!(brigade.strength, 38);
        assert_eq!(brigade.aa, 0);
        assert_eq!((brigade.raw_off, brigade.raw_def), (89, 116));
    }

    #[test]
    fn reduced_sabratha_keeps_its_printed_reduction() {
        let full = formation("60th Sabratha Division").expect("full Sabratha");
        let reduced = formation("Sabratha Division (reduced)").expect("reduced Sabratha");
        assert_eq!(full.strength, 63);
        assert_eq!(reduced.strength, 9);
        assert_eq!(reduced.morale, -1);
    }

    #[test]
    fn the_errata_divisions_are_rated_from_their_sheets() {
        // HQ, two regimental HQs, six battalions, MG, AT, artillery, engineers
        // and, except in Marmarica, a Bersaglieri company.
        for (name, strength) in [
            ("61st Sirte Division", 66),
            ("62nd Marmarica Division", 62),
            ("63rd Cirene Division", 63),
        ] {
            let rating = formation(name).expect(name);
            assert_eq!(rating.strength, strength, "{name}");
            assert_eq!(rating.morale, -1, "{name}");
        }
    }

    #[test]
    fn missing_joins_do_not_invent_ratings() {
        assert!(formation("10th Army Infantry").is_none());
        assert!(formation("RAF No.202 Group").is_none());
    }

    const FALLBACK_NAMES: [&str; 6] = [
        "10th Army Infantry",
        "22nd Guards Bde",
        "22nd Guards Brigade",
        "32nd Army Tank Bde",
        "RAF No.202 Group",
        "Regia Aeronautica",
    ];

    fn scenario_ids() -> impl Iterator<Item = &'static str> {
        crate::Scenario::ids()
            .iter()
            .copied()
            .chain(std::iter::once("el-alamein"))
    }

    #[test]
    fn every_scenario_counter_resolves_or_is_a_documented_fallback() {
        for id in scenario_ids() {
            let scenario = crate::Scenario::by_id(id).expect(id);
            let listed = listing(id);
            for occ in collect_occurrences(&scenario) {
                let rows = listed
                    .get(&(occ.turn, occ.side, occ.name.clone()))
                    .unwrap_or_else(|| panic!("{id}: {} is not in the file", occ.name));
                // Only the setups list battalions for these two brigades (§61.31, §62.31).
                let listed_brigade = match occ.name.as_str() {
                    "22nd Guards Bde" => ["crusader", "desert-fox", "campaign-rommel"].contains(&id),
                    "32nd Army Tank Bde" => id == "crusader",
                    _ => false,
                };
                let fallback = FALLBACK_NAMES.contains(&occ.name.as_str()) && !listed_brigade;
                assert_eq!(
                    rows.is_empty(),
                    fallback,
                    "{id}: {} has no elements and is not a documented fallback",
                    occ.name
                );
            }
            assert_eq!(
                listed.len(),
                collect_occurrences(&scenario).len(),
                "{id}: the file lists a counter the scenario does not field"
            );
        }
    }

    #[test]
    fn active_sub_unit_is_removed_from_its_parent() {
        let scenario = crate::Scenario::by_id("crusader").expect("crusader");
        let division = scenario
            .units
            .iter()
            .find(|u| u.name == "15th Panzer Division")
            .expect("15th Panzer Division");
        let support = scenario
            .units
            .iter()
            .find(|u| u.name == "7th Support Group")
            .expect("7th Support Group");
        // Fielded beside their own sub-units, so neither counts them twice.
        assert_eq!(division.strength, 65);
        assert_eq!(support.strength, 30);
    }

    #[test]
    fn non_concurrent_sub_unit_does_not_shrink_its_parent() {
        let campaign = crate::Scenario::by_id("campaign").expect("campaign");
        let fourth = campaign
            .units
            .iter()
            .find(|u| u.name == "4th Indian Division")
            .expect("4th Indian Division");
        assert_eq!(fourth.strength, formation("4th Indian Division").unwrap().strength);
        let sixth = campaign
            .units
            .iter()
            .find(|u| u.name == "6th Australian Division")
            .expect("6th Australian Division");
        assert_eq!(
            sixth.strength,
            formation("6th Australian Division").unwrap().strength
        );
        assert!(campaign.rules.ob_splits.iter().any(|s| {
            s.turn == 9
                && s.parent == "6th Australian Division"
                && s.child == "19th Australian Bde"
        }));
        let ninth = campaign
            .reinforcements
            .iter()
            .find(|(t, u)| *t == 86 && u.name == "9th Australian Division")
            .map(|(_, u)| u)
            .expect("9th Australian Division arrival");
        assert_eq!(
            ninth.strength,
            formation("9th Australian Division").unwrap().strength
        );
        for id in ["campaign", "graziani", "compass-full"] {
            let scenario = crate::Scenario::by_id(id).unwrap();
            let second_nz = scenario
                .units
                .iter()
                .find(|u| u.name == "2nd NZ Division")
                .unwrap_or_else(|| panic!("{id}: 2nd NZ Division"));
            assert_eq!(
                second_nz.strength,
                formation("2nd NZ Division").unwrap().strength,
                "{id}: initial NZ division is not shrunken by later brigades"
            );
        }
    }

    #[test]
    fn compass_has_no_mid_game_counter_replacement() {
        let scenario = crate::default_scenario();
        assert!(scenario.units.iter().any(|u| u.name == "21st Panzer Division"));
        assert!(!scenario
            .units
            .iter()
            .chain(scenario.reinforcements.iter().map(|(_, u)| u))
            .any(|u| u.name == "5th Light Division"));
    }

    #[test]
    fn every_scenario_keeps_each_ob_row_on_one_live_counter() {
        for id in scenario_ids() {
            let scenario = crate::Scenario::by_id(id).expect(id);
            let occurrences = collect_occurrences(&scenario);
            let sim = simulate(&occurrences, &listing(id), &scenario.rules.withdrawals);
            for (index, snap) in sim.snapshots.iter().enumerate() {
                let turn = index + 1;
                let mut owners: HashMap<(crate::Side, String), String> = HashMap::new();
                for (side, name, rows) in snap {
                    for row in rows {
                        if let Some(prev) =
                            owners.insert((*side, row.clone()), name.clone())
                        {
                            panic!(
                                "{id} turn {turn}: OB row {row} held by both {prev} and {name}"
                            );
                        }
                    }
                }
            }
        }

        let campaign = crate::Scenario::by_id("campaign").expect("campaign");
        let parents: Vec<&str> = campaign
            .rules
            .ob_splits
            .iter()
            .filter(|s| s.turn == 49 && s.child == "200th Rifle Regt")
            .map(|s| s.parent.as_str())
            .collect();
        assert!(
            parents.contains(&"5th Light Division") && parents.contains(&"15th Panzer Division"),
            "200th Rifle Regt splits its two rows from their own parents: {parents:?}"
        );
        let child = campaign
            .reinforcements
            .iter()
            .find(|(t, s)| *t == 49 && s.name == "200th Rifle Regt")
            .map(|(_, s)| s.strength)
            .expect("200th Rifle Regt arrival");
        let split_total: u32 = campaign
            .rules
            .ob_splits
            .iter()
            .filter(|s| s.turn == 49 && s.child == "200th Rifle Regt")
            .map(|s| u32::from(s.strength))
            .sum();
        assert_eq!(split_total, u32::from(child));
    }

    #[test]
    fn flying_column_leaves_the_free_french_brigade_when_it_lands() {
        let rommel = crate::Scenario::by_id("campaign-rommel").expect("campaign-rommel");
        let brigade = rommel
            .reinforcements
            .iter()
            .find(|(t, s)| *t == 37 && s.name == "1st Free French Bde")
            .map(|(_, s)| s)
            .expect("1st Free French Bde arrival");
        assert_eq!(brigade.strength, 40, "the brigade arrives with the Flying Column");
        let column = rommel
            .reinforcements
            .iter()
            .find(|(t, s)| *t == 70 && s.name == "1st FF Flying Column")
            .map(|(_, s)| s)
            .expect("Flying Column arrival");
        assert_eq!(column.strength, formation("1st FF Flying Column").unwrap().strength);
        let split_total: u32 = rommel
            .rules
            .ob_splits
            .iter()
            .filter(|s| s.turn == 70 && s.child == "1st FF Flying Column")
            .map(|s| u32::from(s.strength))
            .sum();
        assert_eq!(split_total, u32::from(column.strength));
    }

    #[test]
    fn aa_counts_only_flak_capable_rows() {
        let seventh = formation("7th Armoured Division").unwrap();
        assert_eq!(seventh.aa, 0, "tank AA does not fire at bombing missions");
        let fifth_light = formation("5th Light Division").unwrap();
        assert!(fifth_light.aa > 0, "flak battalions contribute AA");
    }

    #[test]
    fn fallback_ground_counters_are_placed_on_the_toe_scale() {
        let scenario = crate::default_scenario();
        let fallback = scenario
            .units
            .iter()
            .find(|u| u.name == "10th Army Infantry")
            .expect("10th Army Infantry counter");
        assert!(formation("10th Army Infantry").is_none());
        assert!(fallback.strength > 20, "ground fallback uses peer TOE: {}", fallback.strength);
        assert!(fallback.raw_off > 0 && fallback.raw_def > 0);
        let air = scenario
            .units
            .iter()
            .find(|u| u.name == "RAF No.202 Group")
            .expect("air counter");
        assert_eq!(air.strength, 12, "air keeps its aircraft-count placeholder");
    }

    #[test]
    fn scenario_counters_carry_the_published_ratings() {
        let scenario = crate::default_scenario();
        let seventh = scenario
            .units
            .iter()
            .find(|u| u.name == "7th Armoured Division")
            .expect("7th Armoured Division counter");
        assert_eq!(seventh.strength, 67);
        assert_eq!(seventh.morale, 2);
        assert_eq!(seventh.aa, 0);
        assert_eq!((seventh.raw_off, seventh.raw_def), (125, 143));
    }
}
