//! Published order-of-battle ratings, aggregated from the named-counter roster.
//!
//! The engine fields one counter per formation, while `docs/data/ob-sample*.md`
//! transcribes the published order of battle as one row per named counter. A
//! formation counter's ratings are therefore built from its named sub-units by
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
//! `data/ob-aliases.tsv` names the OB rows belonging to each scenario counter
//! (a whole group, a parent slice, or named rows), so a counter such as a
//! division's brigade can be resolved without inventing a second hierarchy.
//! Ratings are resolved against the counters on the map at that deployment or
//! arrival, honouring withdrawals and tracking each OB row to one live counter.
//! A later child splits its rows from every parent holding them; a later parent
//! excludes rows already held by an active child. Ground counters with no usable
//! roster row take a peer average of the same side/size/type so they stay on the
//! TOE scale (air counters keep their aircraft-count placeholder).
//! Parenthesised restricted ratings (`(n)`) are counted at their printed value;
//! the §4.46a ammo-dependent restriction is not modelled.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const ROSTERS: [&str; 2] = [
    include_str!("../../../docs/data/ob-sample.md"),
    include_str!("../../../docs/data/ob-sample2.md"),
];
const ALIASES: &str = include_str!("../data/ob-aliases.tsv");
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
    /// §50.14: Ammunition Points to fire the whole counter once.
    pub ammo_rate: u16,
    /// TOE points of infantry type.
    pub infantry_toe: u8,
    /// Infantry battalions and companies (§52.41), one per roster row.
    pub battalions: u8,
    /// HQ and engineer TOE points (§51.13).
    pub hq_toe: u8,
}

#[derive(Clone, Debug)]
struct Row {
    group: String,
    name: String,
    parent: String,
    kind: String,
    toe: u32,
    raw_off: u32,
    raw_def: u32,
    aa: u32,
    fuel_rate: u32,
    ammo_rate: u32,
    infantry_toe: u32,
    battalions: u32,
    hq_toe: u32,
    morale: Option<i32>,
}

#[derive(Clone, Debug)]
enum Alias {
    Group(String),
    Groups(Vec<String>),
    Rows(Vec<String>),
    Parent { group: String, code: String, hq: String },
    ReducedSabratha,
    Fallback,
}

#[derive(Default)]
struct Table {
    rows: Vec<Row>,
    groups: HashMap<String, Vec<usize>>,
    by_name: HashMap<String, usize>,
    aliases: HashMap<String, Alias>,
}

static TABLE: OnceLock<Table> = OnceLock::new();

fn table() -> &'static Table {
    TABLE.get_or_init(build)
}

/// Look up a scenario counter's published aggregate. `None` means the roster
/// has no usable row for it (unknown join, air unit, or abstraction); callers
/// keep their existing placeholder ratings.
pub fn formation(name: &str) -> Option<Rating> {
    let t = table();
    let alias = t.aliases.get(name)?;
    let rows = t.select(alias).ok()?;
    aggregate(&rows)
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
    base_len: usize,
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

/// Recompute every OB-backed counter in a scenario against the counters that
/// are on the map at the same time. Deployments and arrivals honour
/// withdrawals, so a parent does not lose rows to a brigade that arrives after
/// it has gone or only after it has been recalled. Rows are tracked per live
/// counter: a later child splits its overlapping rows from every parent that
/// currently holds them, while a later parent excludes rows already held by an
/// active child. Ground counters with no usable roster row take a peer average
/// of the same side/size/type so they stay on the TOE scale; air counters keep
/// their aircraft-count placeholder.
pub fn apply_scenario(scenario: &mut crate::Scenario) {
    let t = table();
    let occurrences = collect_occurrences(scenario);
    let mut base: HashMap<String, Vec<Row>> = HashMap::new();
    for occ in &occurrences {
        if base.contains_key(&occ.name) {
            continue;
        }
        let Some(alias) = t.aliases.get(&occ.name) else {
            continue;
        };
        if matches!(alias, Alias::Fallback) {
            continue;
        }
        if let Ok(rows) = t.select(alias) {
            base.insert(occ.name.clone(), rows);
        }
    }

    let sim = simulate(&occurrences, &base, &scenario.rules.withdrawals);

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
    base: &HashMap<String, Vec<Row>>,
    withdrawals: &[crate::campaign::Withdrawal],
) -> Simulation {
    let mut row_by_name: HashMap<String, Row> = HashMap::new();
    for rows in base.values() {
        for row in rows {
            row_by_name
                .entry(row.name.clone())
                .or_insert_with(|| row.clone());
        }
    }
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
        if !indices.is_empty() {
            let lens: Vec<usize> = indices
                .iter()
                .map(|&i| base.get(&occurrences[i].name).map_or(0, Vec::len))
                .collect();
            let mut own_sets: Vec<HashSet<String>> = indices
                .iter()
                .map(|&i| {
                    base.get(&occurrences[i].name)
                        .map(|rows| rows.iter().map(|r| r.name.clone()).collect())
                        .unwrap_or_default()
                })
                .collect();

            // Same-turn arrivals: the smaller selection owns shared rows, so an
            // initial parent/child pair is statically split at deployment.
            for i in 0..indices.len() {
                for j in (i + 1)..indices.len() {
                    let oi = &occurrences[indices[i]];
                    let oj = &occurrences[indices[j]];
                    if oi.side != oj.side {
                        continue;
                    }
                    let shared: Vec<String> =
                        own_sets[i].intersection(&own_sets[j]).cloned().collect();
                    if shared.is_empty() {
                        continue;
                    }
                    let i_wins = (lens[i], oi.name.as_str()) <= (lens[j], oj.name.as_str());
                    let loser = if i_wins {
                        &mut own_sets[j]
                    } else {
                        &mut own_sets[i]
                    };
                    for row in shared {
                        loser.remove(&row);
                    }
                }
            }

            for (pos, &idx) in indices.iter().enumerate() {
                let occ = &occurrences[idx];
                let mut own = std::mem::take(&mut own_sets[pos]);
                for peer in active.iter_mut() {
                    if peer.side != occ.side {
                        continue;
                    }
                    let overlap: Vec<String> =
                        own.intersection(&peer.held).cloned().collect();
                    if overlap.is_empty() {
                        continue;
                    }
                    if lens[pos] >= peer.base_len {
                        // A larger (or equal) counter arriving later does not
                        // take rows already held by an active child/peer.
                        for row in overlap {
                            own.remove(&row);
                        }
                    } else {
                        // A child arriving later splits the overlap out of every
                        // parent that still holds it.
                        let rows: Vec<Row> = overlap
                            .iter()
                            .filter_map(|name| row_by_name.get(name).cloned())
                            .collect();
                        for row in &overlap {
                            peer.held.remove(row);
                        }
                        if let Some(contribution) = aggregate(&rows) {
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
                                    fuel_rate: contribution.fuel_rate,
                                });
                            }
                        }
                    }
                }
                let rows: Vec<Row> = own
                    .iter()
                    .filter_map(|name| row_by_name.get(name).cloned())
                    .collect();
                ratings[idx] = aggregate(&rows);
                active.push(ActiveState {
                    side: occ.side,
                    name: occ.name.clone(),
                    base_len: lens[pos],
                    held: own,
                });
            }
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

#[cfg(test)]
fn selection_key(rows: &[Row]) -> String {
    let mut names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    names.sort_unstable();
    names.join("\0")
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
    })
}

fn build() -> Table {
    let mut table = Table::default();
    for text in ROSTERS {
        parse_roster(text, &mut table);
    }
    for line in ALIASES.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(name) = parts.next() else { continue };
        let Some(kind) = parts.next() else { continue };
        let args: Vec<String> = parts.map(str::to_string).collect();
        let alias = match kind {
            "group" if args.len() == 1 => Alias::Group(args[0].clone()),
            "groups" if !args.is_empty() => Alias::Groups(args),
            "rows" if !args.is_empty() => Alias::Rows(args),
            "parent" if args.len() == 3 => Alias::Parent {
                group: args[0].clone(),
                code: args[1].clone(),
                hq: args[2].clone(),
            },
            "reduced_sabratha" => Alias::ReducedSabratha,
            "fallback" => Alias::Fallback,
            other => panic!("bad alias kind {other:?} for {name:?}"),
        };
        table.aliases.insert(name.to_string(), alias);
    }
    table
}

fn parse_roster(text: &str, table: &mut Table) {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut heading: Option<String> = None;
    while i < lines.len() {
        let line = lines[i];
        if let Some(h) = line.strip_prefix("### ") {
            heading = Some(h.trim().to_string());
            i += 1;
            continue;
        }
        if line.starts_with("## ") || line.starts_with("# ") {
            heading = None;
        }
        if heading.is_some()
            && line.starts_with('|')
            && i + 1 < lines.len()
            && is_separator(lines[i + 1])
        {
            let header = table_cells(line);
            if header.iter().any(|c| c == "Unit")
                && header.iter().any(|c| c == "TOE")
                && header.iter().any(|c| c == "Assault off")
                && header.iter().any(|c| c == "Morale basic")
            {
                let mut j = i + 2; // header + separator
                while j < lines.len() && lines[j].starts_with('|') {
                    let cells = table_cells(lines[j]);
                    if cells.len() == header.len() {
                        if let Some(row) =
                            make_row(heading.as_deref().unwrap(), &header, &cells)
                        {
                            let idx = table.rows.len();
                            if table.by_name.insert(row.name.clone(), idx).is_some() {
                                panic!("duplicate OB row {:?}", row.name);
                            }
                            table
                                .groups
                                .entry(row.group.clone())
                                .or_default()
                                .push(idx);
                            table.rows.push(row);
                        }
                    }
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn table_cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

fn is_separator(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn make_row(group: &str, header: &[String], cells: &[String]) -> Option<Row> {
    let get = |name: &str| -> &str {
        header
            .iter()
            .position(|h| h == name)
            .and_then(|i| cells.get(i))
            .map(String::as_str)
            .unwrap_or("")
    };
    let parent = match header
        .iter()
        .position(|h| h == "Parent" || h == "Parent / attachment")
    {
        Some(i) => cells.get(i).map(String::as_str).unwrap_or(""),
        None => "",
    };
    let toe_vec = numbers(get("TOE"));
    let off_vec = numbers(get("Assault off"));
    let def_vec = numbers(get("Assault def"));
    let aa_vec = numbers(get("AA"));
    let kind = get("Type");
    let weapons = header
        .iter()
        .position(|h| h.starts_with("Weapon components"))
        .and_then(|i| cells.get(i))
        .map(String::as_str)
        .unwrap_or("");
    Some(Row {
        group: group.to_string(),
        name: get("Unit").to_string(),
        parent: parent.to_string(),
        kind: kind.to_string(),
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
        // §50.2: barrage costs 4 per TOE point, close assault 2.
        ammo_rate: toe_vec.iter().sum::<u32>() * if kind.starts_with("Artillery") { 4 } else { 2 },
        infantry_toe: if is_infantry(kind) { toe_vec.iter().sum() } else { 0 },
        battalions: u32::from(is_infantry(kind)),
        hq_toe: if is_hq_or_engineer(kind) { toe_vec.iter().sum() } else { 0 },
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

impl Table {
    fn select(&self, alias: &Alias) -> Result<Vec<Row>, String> {
        match alias {
            Alias::Fallback => Ok(Vec::new()),
            Alias::Group(heading) => Ok(self.group(heading)?.into_iter().cloned().collect()),
            Alias::Groups(headings) => {
                let mut out = Vec::new();
                for h in headings {
                    out.extend(self.group(h)?.into_iter().cloned());
                }
                Ok(out)
            }
            Alias::Rows(names) => {
                let mut out = Vec::new();
                for name in names {
                    let &i = self
                        .by_name
                        .get(name)
                        .ok_or_else(|| format!("unknown OB row {name:?}"))?;
                    out.push(self.rows[i].clone());
                }
                Ok(out)
            }
            Alias::Parent { group, code, hq } => {
                let rows = self.group(group)?;
                if !rows.iter().any(|r| &r.name == hq) {
                    return Err(format!("unknown OB HQ row {hq:?} in {group:?}"));
                }
                Ok(rows
                    .into_iter()
                    .filter(|r| &r.parent == code || &r.name == hq)
                    .cloned()
                    .collect())
            }
            Alias::ReducedSabratha => {
                // §61.41: the Sabratha has lost its six infantry battalions;
                // its MG battalion and artillery regiment are each reduced to
                // 1 TOE point. Other counters stay as printed.
                let mut out = Vec::new();
                for row in self.group("60th Sabratha Division")? {
                    if row.kind == "Infantry" {
                        continue;
                    }
                    let mut row = row.clone();
                    if row.name == "60th Machinegun Bn" || row.name == "42 Artillery Regt" {
                        let old_toe = row.toe.max(1);
                        let scale = |v: u32| (v + old_toe / 2) / old_toe;
                        row.toe = 1;
                        row.raw_off = scale(row.raw_off);
                        row.raw_def = scale(row.raw_def);
                        row.aa = scale(row.aa);
                    }
                    out.push(row);
                }
                Ok(out)
            }
        }
    }

    fn group(&self, heading: &str) -> Result<Vec<&Row>, String> {
        let indices = self
            .groups
            .get(heading)
            .ok_or_else(|| format!("unknown OB heading {heading:?}"))?;
        Ok(indices.iter().map(|&i| &self.rows[i]).collect())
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

    #[test]
    fn every_non_fallback_alias_resolves_to_a_rating() {
        let t = table();
        assert!(!t.aliases.is_empty());
        for (name, alias) in &t.aliases {
            if matches!(alias, Alias::Fallback) {
                continue;
            }
            let rows = t
                .select(alias)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                aggregate(&rows).is_some(),
                "{name}: selection has no usable TOE/morale"
            );
        }
    }

    #[test]
    fn every_roster_weapon_has_a_fuel_rate() {
        for text in ROSTERS {
            let mut column = None;
            for line in text.lines() {
                if !line.starts_with('|') {
                    column = None;
                    continue;
                }
                let cells = table_cells(line);
                if cells.iter().any(|c| c == "Unit") {
                    let rated = cells.iter().any(|c| c == "Assault off")
                        && cells.iter().any(|c| c == "Morale basic");
                    column = cells
                        .iter()
                        .position(|c| c.starts_with("Weapon components"))
                        .filter(|_| rated)
                        .map(|i| (i, cells.len()));
                    continue;
                }
                let Some((i, len)) = column else { continue };
                if is_separator(line) || cells.len() != len {
                    continue;
                }
                for part in cells[i].split(';') {
                    let name = weapon_name(part);
                    assert!(
                        weapon_rates().contains_key(name),
                        "no fuel rate for {name:?}"
                    );
                }
            }
        }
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
                ammo_rate: 158,
                infantry_toe: 12,
                battalions: 2,
                hq_toe: 3,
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
        assert_eq!(brigade.strength, 15);
        assert_eq!(brigade.aa, 0);
        assert_eq!((brigade.raw_off, brigade.raw_def), (45, 45));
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
            let specs = scenario
                .units
                .iter()
                .chain(scenario.reinforcements.iter().map(|(_, s)| s));
            for spec in specs {
                let resolved = formation(&spec.name).is_some();
                let fallback = FALLBACK_NAMES.contains(&spec.name.as_str());
                assert!(
                    resolved || fallback,
                    "{id}: {} has no alias and is not a fallback",
                    spec.name
                );
            }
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
        assert!(division.strength < formation("15th Panzer Division").unwrap().strength);
        let support = scenario
            .units
            .iter()
            .find(|u| u.name == "7th Support Group")
            .expect("7th Support Group");
        assert!(support.strength < formation("7th Support Group").unwrap().strength);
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
    fn equal_selections_never_share_a_turn() {
        let t = table();
        for id in scenario_ids() {
            let scenario = crate::Scenario::by_id(id).expect(id);
            let mut base: HashMap<String, String> = HashMap::new();
            for spec in scenario
                .units
                .iter()
                .chain(scenario.reinforcements.iter().map(|(_, s)| s))
            {
                if base.contains_key(&spec.name) {
                    continue;
                }
                if let Some(alias) = t.aliases.get(&spec.name) {
                    if !matches!(alias, Alias::Fallback) {
                        if let Ok(rows) = t.select(alias) {
                            base.insert(spec.name.clone(), selection_key(&rows));
                        }
                    }
                }
            }
            let mut occurrences: Vec<(u32, crate::Side, String)> = Vec::new();
            for spec in &scenario.units {
                occurrences.push((1, spec.side, spec.name.clone()));
            }
            for (turn, spec) in &scenario.reinforcements {
                occurrences.push((*turn, spec.side, spec.name.clone()));
            }
            let max_turn = scenario
                .turn_horizon
                .max(occurrences.iter().map(|o| o.0).max().unwrap_or(1));
            let mut active: Vec<(crate::Side, String)> = Vec::new();
            for turn in 1..=max_turn {
                for w in scenario.rules.withdrawals.iter().filter(|w| w.turn == turn) {
                    if let Some(pos) = active
                        .iter()
                        .position(|(s, n)| *s == w.side && *n == w.name)
                    {
                        active.remove(pos);
                    }
                }
                for (_, side, name) in occurrences.iter().filter(|o| o.0 == turn) {
                    if let Some(key) = base.get(name) {
                        if let Some(other) = active.iter().find(|(s, n)| {
                            *s == *side && n != name && base.get(n) == Some(key)
                        }) {
                            panic!(
                                "{id} turn {turn}: {name} and {} share the same OB selection",
                                other.1
                            );
                        }
                    }
                    active.push((*side, name.clone()));
                }
            }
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
        let t = table();
        for id in scenario_ids() {
            let scenario = crate::Scenario::by_id(id).expect(id);
            let occurrences = collect_occurrences(&scenario);
            let mut base: HashMap<String, Vec<Row>> = HashMap::new();
            for occ in &occurrences {
                if base.contains_key(&occ.name) {
                    continue;
                }
                if let Some(alias) = t.aliases.get(&occ.name) {
                    if !matches!(alias, Alias::Fallback) {
                        if let Ok(rows) = t.select(alias) {
                            base.insert(occ.name.clone(), rows);
                        }
                    }
                }
            }
            let sim = simulate(&occurrences, &base, &scenario.rules.withdrawals);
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
    fn free_french_row_moves_from_company_to_flying_column_once() {
        let rommel = crate::Scenario::by_id("campaign-rommel").expect("campaign-rommel");
        let brigade = rommel
            .reinforcements
            .iter()
            .find(|(t, s)| *t == 37 && s.name == "1st Free French Bde")
            .map(|(_, s)| s)
            .expect("1st Free French Bde arrival");
        assert_eq!(brigade.strength, 37, "active motor company keeps its row");
        let column = rommel
            .reinforcements
            .iter()
            .find(|(t, s)| *t == 70 && s.name == "1st FF Flying Column")
            .map(|(_, s)| s)
            .expect("Flying Column arrival");
        assert_eq!(column.strength, formation("1st FF Flying Column").unwrap().strength);
        assert!(rommel.rules.withdrawals.iter().any(|w| {
            w.turn == 70 && w.side == crate::Side::Allied && w.name == "1st Free French Motor Coy"
        }));
        assert!(
            !rommel
                .rules
                .ob_splits
                .iter()
                .any(|s| s.child == "1st FF Flying Column"),
            "the brigade cannot split a row it does not hold"
        );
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
