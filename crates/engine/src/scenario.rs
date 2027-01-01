//! Scenarios: bounded map + roster + victory horizon.

use crate::map::{Hex, Map, Terrain};
use crate::side::{Nationality, Side};
use crate::unit::{Organization, UnitType};
use crate::campaign::CampaignRules;
use serde::{Deserialize, Serialize};

mod campaign;
pub use campaign::{
    campaign_rommel_scenario, campaign_scenario, graziani_scenario, last_chance_scenario,
    long_retreat_scenario,
};

/// A unit to place on the map at scenario start (or as a reinforcement).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitSpec {
    pub name: String,
    pub side: Side,
    pub nationality: Nationality,
    pub kind: UnitType,
    /// TOE strength points; filled from the order of battle when a roster row is available.
    pub strength: u8,
    pub organization: Organization,
    pub morale: i8,
    /// Flak points from the order of battle (0 for unresolved/air placeholders).
    #[serde(default)]
    pub aa: u8,
    /// Raw close-assault points at full strength, attacking.
    #[serde(default)]
    pub raw_off: u16,
    /// Raw close-assault points at full strength, defending.
    #[serde(default)]
    pub raw_def: u16,
    /// Fuel Points per 5 CP at full strength (0 = unrated).
    #[serde(default)]
    pub fuel_rate: u16,
    #[serde(default)]
    pub ammo_rate: u16,
    #[serde(default)]
    pub infantry_toe: u8,
    #[serde(default)]
    pub battalions: u8,
    #[serde(default)]
    pub hq_toe: u8,
    #[serde(default)]
    pub raw_barrage: u16,
    #[serde(default)]
    pub line_battalions: u8,
    pub row: i16,
    pub col: i16,
}

impl UnitSpec {
    fn new(
        name: &str,
        side: Side,
        nationality: Nationality,
        kind: UnitType,
        strength: u8,
        organization: Organization,
        morale: i8,
        row: i16,
        col: i16,
    ) -> Self {
        // Placeholders: the scenario's file rates the counter (`Scenario::rated`).
        let (off, def) = crate::unit::placeholder_assault(kind);
        let aa = crate::unit::placeholder_aa(kind);
        let raw_off = u16::from(strength) * u16::from(off);
        let raw_def = u16::from(strength) * u16::from(def);
        let fuel_rate = 0;
        UnitSpec {
            name: name.to_string(),
            side,
            nationality,
            kind,
            strength,
            organization,
            morale,
            aa,
            raw_off,
            raw_def,
            fuel_rate,
            ammo_rate: 0,
            infantry_toe: 0,
            battalions: 0,
            hq_toe: 0,
            raw_barrage: 0,
            line_battalions: 0,
            row,
            col,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub name: String,
    pub turn_horizon: u32,
    /// Calendar start (year, month 1–12) of Game-Turn 1.
    pub start_year: u32,
    pub start_month: u32,
    pub map: Map,
    pub units: Vec<UnitSpec>,
    /// (arrival turn, unit spec). Arrival turn is 1-based, evaluated at turn start.
    pub reinforcements: Vec<(u32, UnitSpec)>,
    /// The lorries a side has for delivery in a week, as the rulebook prints them
    /// (§61.35/§61.43, §62.34/§62.44, §63.34/§63.44). Empty means the engine's own
    /// allowance, which is what the reduced scenarios use.
    #[serde(default)]
    pub trucks: Vec<(Side, u32)>,
    /// The printed victory conditions, withdrawals and port captures. The default
    /// is the plain objective count.
    #[serde(default)]
    pub rules: CampaignRules,
}

/// The Phase-1 scenario: a coastal-desert slice of the Via Balbia theatre,
/// faithful in structure to CNA's Operation-Compass era at a reduced counter count.
pub fn default_scenario() -> Scenario {
    let mut map = Map::new_grid(14, 28);

    // Land south of the Mediterranean (row 0 stays Sea).
    map.fill_terrain(1..14, 0..28, Terrain::Desert);
    // Coastline.
    map.fill_terrain(1..2, 2..26, Terrain::Coast);
    // Via Balbia — the coastal road, the theatre's supply artery.
    map.fill_terrain(2..3, 2..26, Terrain::Road);
    // Escarpment line (Libyan plateau) — channels movement toward the coast road.
    map.fill_terrain(7..10, 4..24, Terrain::Escarpment);
    // Inland desert track (secondary route).
    map.fill_terrain(5..6, 8..22, Terrain::Track);
    // Rough and mountain patches (the Jebel).
    map.set_terrain(6, 12, Terrain::Rough);
    map.set_terrain(6, 16, Terrain::Rough);
    map.set_terrain(6, 14, Terrain::Mountain);
    map.set_terrain(6, 18, Terrain::Mountain);
    // Oases and villages.
    map.set_terrain(5, 5, Terrain::Oasis);
    map.set_terrain(5, 21, Terrain::Oasis);
    map.set_terrain(10, 24, Terrain::Oasis);
    map.set_terrain(3, 16, Terrain::Village);
    map.set_terrain(6, 10, Terrain::Village);
    map.set_terrain(9, 18, Terrain::Village);

    // Supply depots / ports. Capacity = weekly supply points (≈ tonnage): 1 point
    // ≈ 1 ton, and a unit eats 4 stores a week, so a port worth a few dozen
    // points starves its whole army. Published port tonnages (docs/cna-rules.md
    // §55): Tripoli & Alexandria are the major ports; Benghazi (~1/6 of Tripoli),
    // Tobruk and Mersa Matruh are minor.
    map.add_depot(2, 3, Side::Axis, "Tripoli", 3000);
    map.add_depot(2, 9, Side::Axis, "Benghazi", 600);
    map.add_depot(2, 14, Side::Axis, "Tobruk", 400);
    map.add_depot(2, 21, Side::Allied, "Mersa Matruh", 800);
    map.add_depot(2, 25, Side::Allied, "Alexandria", 3000);

    // Victory objectives (the contested coastal fortresses).
    map.add_objective(4, 14, "Tobruk");
    map.add_objective(4, 16, "Bardia");
    map.add_objective(5, 18, "Halfaya Pass");

    // The same cities on the reduced map.
    for (row, col, level) in [(2, 9, 2), (2, 14, 2), (4, 14, 2), (4, 16, 2), (2, 25, 3)] {
        map.add_city(row, col, level);
    }

    let allied = Side::Allied;
    let axis = Side::Axis;
    let br = Nationality::British;
    let cw = Nationality::Commonwealth;
    let ger = Nationality::German;
    let ita = Nationality::Italian;

    let units = vec![
        // Commonwealth Eighth Army (east, around Mersa Matruh / Alexandria).
        // Strength, morale and ratings come from the OB; the literals here are
        // fallback placeholders for counters with no published roster row.
        UnitSpec::new("7th Armoured Division", allied, br, UnitType::Armor, 6, Organization::Division, 1, 3, 23),
        UnitSpec::new("4th Indian Division", allied, cw, UnitType::Infantry, 6, Organization::Division, 1, 3, 21),
        UnitSpec::new("6th Australian Division", allied, cw, UnitType::Infantry, 5, Organization::Division, 2, 3, 21),
        UnitSpec::new("Western Desert Force Arty", allied, br, UnitType::Artillery, 3, Organization::Brigade, 0, 3, 21),
        UnitSpec::new("RAF No.202 Group", allied, br, UnitType::Air, 12, Organization::Company, 0, 3, 25),
        UnitSpec::new("2nd NZ Division", allied, cw, UnitType::Infantry, 5, Organization::Division, 1, 3, 22),
        UnitSpec::new("9th Australian Division", allied, cw, UnitType::Infantry, 5, Organization::Division, 1, 4, 22),
        // Axis: Panzergruppe Afrika + Italian Tenth Army (west, Tripoli / Benghazi).
        UnitSpec::new("15th Panzer Division", axis, ger, UnitType::Armor, 5, Organization::Division, 2, 3, 4),
        UnitSpec::new("21st Panzer Division", axis, ger, UnitType::Armor, 4, Organization::Division, 2, 3, 4),
        UnitSpec::new("90th Light Division", axis, ger, UnitType::Motorized, 4, Organization::Division, 1, 3, 5),
        UnitSpec::new("Ariete Armoured", axis, ita, UnitType::Armor, 3, Organization::Division, 0, 3, 9),
        UnitSpec::new("Trento Motorized", axis, ita, UnitType::Motorized, 4, Organization::Division, 0, 3, 9),
        UnitSpec::new("10th Army Infantry", axis, ita, UnitType::Infantry, 5, Organization::Division, -1, 3, 10),
        UnitSpec::new("Brescia Division", axis, ita, UnitType::Infantry, 4, Organization::Division, -1, 4, 9),
        UnitSpec::new("Pavia Division", axis, ita, UnitType::Infantry, 3, Organization::Division, -1, 4, 10),
        UnitSpec::new("Regia Aeronautica", axis, ita, UnitType::Air, 9, Organization::Company, 0, 3, 3),
    ];

    let reinforcements = vec![
        (4, UnitSpec::new("2nd Armoured Division", allied, br, UnitType::Armor, 4, Organization::Division, 1, 2, 25)),
        (5, UnitSpec::new("22nd Armoured Brigade", allied, br, UnitType::Armor, 3, Organization::Brigade, 1, 2, 25)),
        (6, UnitSpec::new("Ramcke Brigade", axis, ger, UnitType::Infantry, 3, Organization::Brigade, 1, 2, 3)),
    ];

    Scenario {
        id: "compass".to_string(),
        name: "Operation Compass (reduced)".to_string(),
        turn_horizon: 12,
        start_year: 1940,
        start_month: 12,
        map,
        units,
        reinforcements,
        trucks: Vec::new(),
        rules: CampaignRules::default(),
    }
    .rated()
}

/// Parse the transcribed map grids and resolve `?` cells to a placeholder:
/// Sea when adjacent to sea or the footprint edge, otherwise the dominant
/// neighboring land terrain. Returns (resolved cells, min_row, min_col).
fn full_map_cells() -> (Vec<(Hex, Terrain)>, i16, i16) {
    let text = include_str!("../../../docs/data/map-terrain.md");
    let sheets: [(char, i16); 5] = [('A', 0), ('B', 33), ('C', 66), ('D', 99), ('E', 132)];
    let mut raw: Vec<(Hex, Option<Terrain>)> = Vec::new();
    for (name, t) in sheets {
        let marker = format!("## Sheet {name}");
        let Some(sec) = text.split(&marker).nth(1) else {
            continue;
        };
        let grid = sec.split("\n## ").next().unwrap_or(sec);
        for line in grid.lines() {
            let mut parts = line.split_whitespace();
            let Ok(rr) = parts.next().unwrap_or("").parse::<i16>() else {
                continue;
            };
            let Some(row) = parts.next() else { continue };
            for (i, ch) in row.chars().enumerate() {
                let cc = i as i16 + 1;
                let q = cc;
                let r = rr + t - (cc + 1) / 2;
                raw.push((Hex::new(q, r), Terrain::from_transcription_code(ch)));
            }
        }
    }
    let by_hex: std::collections::HashMap<Hex, Terrain> = raw
        .iter()
        .filter_map(|(h, t)| t.map(|tt| (*h, tt)))
        .collect();

    let cells: Vec<(Hex, Terrain)> = raw
        .iter()
        .filter_map(|(h, t)| match t {
            Some(tt) => Some((*h, *tt)),
            None => {
                let nbrs: Vec<Terrain> = h
                    .neighbors()
                    .iter()
                    .filter_map(|n| by_hex.get(n).copied())
                    .collect();
                if nbrs.is_empty() {
                    // Isolated `?` outside the footprint — not a playable hex.
                    None
                } else if nbrs.iter().filter(|t| **t == Terrain::Sea).count() * 2 > nbrs.len() {
                    // A coastal `?` is Sea only when most of what is known about
                    // it is Sea. Deciding on a single sea neighbour walled off the
                    // Nile Delta and left one-hex islands at Alexandria, Tobruk and
                    // Bardia: a garrison on one of those can never sortie, and every
                    // order it is given is refused.
                    Some((*h, Terrain::Sea))
                } else {
                    // Ties are common (an ambiguous cell between two kinds of
                    // ground) and a `HashMap`'s iteration order is randomised per
                    // process, which made the map - and so every record built on
                    // it - differ between runs. Rank by count, then by a name that
                    // does not depend on hashing.
                    let mut counts: std::collections::HashMap<Terrain, u32> = std::collections::HashMap::new();
                    for t in &nbrs {
                        *counts.entry(*t).or_insert(0u32) += 1;
                    }
                    let mut ranked: Vec<(Terrain, u32)> = counts.into_iter().collect();
                    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| format!("{:?}", a.0).cmp(&format!("{:?}", b.0))));
                    let d = ranked.first().map(|(t, _)| *t).unwrap_or(Terrain::Clear);
                    Some((*h, d))
                }
            }
        })
        .collect();

    let min_row = cells.iter().map(|(h, _)| h.r).min().unwrap_or(0);
    let min_col = cells.iter().map(|(h, _)| h.to_offset().1).min().unwrap_or(0);
    (cells, min_row, min_col)
}

/// The swamp hexes a road or railway crosses (\u00a78.37): a unit enters these at
/// the road cost instead of being barred by the swamp. Transcribed from the map
/// image; the rest of the road network is not yet encoded.
const SWAMP_ROAD_HEXES: &[(char, i16, i16)] = &[
    ('E', 33, 12),
    ('E', 34, 12),
    ('E', 34, 13),
    ('E', 34, 14),
    ('E', 39, 21),
];

/// Mark the road/rail crossings over swamp on the full map. Shares
/// [`Theatre::at`]'s printed-coordinate conversion.
fn add_full_map_roads(map: &mut Map, min_row: i16, min_col: i16) {
    for &(sheet, cc, rr) in SWAMP_ROAD_HEXES {
        let t = match sheet {
            'A' => 0,
            'B' => 33,
            'C' => 66,
            'D' => 99,
            _ => 132,
        };
        let (row, col) = Hex::new(cc, rr + t - (cc + 1) / 2).to_offset();
        map.add_road(Hex::from_offset(row - min_row, col - min_col));
    }
}

/// Parse the transcribed CNA map (docs/data/map-terrain.md) into a full `Map`.
/// Every in-zone hex carries terrain read from the map; swamp hexes crossed by a
/// road or railway are recorded in [`Map::roads`] so \u00a78.37 lets units enter them.
pub fn full_map() -> Map {
    let (cells, min_row, min_col) = full_map_cells();
    let mut map = Map::from_axial_hexes(cells);
    add_full_map_roads(&mut map, min_row, min_col);
    map
}

/// The Italian Campaign / Operation Compass setup on the full transcribed map
/// (§60.23, GT1/OS1). Ports, objectives, and formations are placed at their
/// printed `ccrr` coordinates (docs/data/compass-setup.md, map-features.md).
/// Unit strengths/morale are placeholders pending full OB wiring.
pub fn compass_scenario() -> Scenario {
    let (mut theatre, units) = compass_base(Theatre::opened());
    let (allied, axis) = (Side::Allied, Side::Axis);
    let (br, cw, ita) = (Nationality::British, Nationality::Commonwealth, Nationality::Italian);
    let (div, bde) = (Organization::Division, Organization::Brigade);

    // Victory objectives.
    for (sheet, cc, rr, name) in [
        ('C', 48, 7, "Tobruk"),
        ('C', 43, 21, "Bardia"),
        ('C', 39, 22, "Halfaya Pass"),
        ('C', 41, 31, "Sidi Barrani"),
        ('C', 36, 18, "Sidi Omar"),
        ('C', 30, 19, "Fort Maddalena"),
        ('C', 1, 27, "Siwa"),
        ('A', 20, 21, "Mersa Brega"),
        ('A', 18, 16, "El Agheila"),
    ] {
        theatre.objective(sheet, cc, rr, name);
    }

    // Reinforcements arriving during the Italian Campaign (GT1–20), routed to
    // their side's entry port. Arrival turns from the OA "Arrives" column, and
    // the port is where `nearest_free` put the formations that deploy on it.
    let (alex_r, alex_c) = theatre.nearest_free(theatre.at('E', 36, 13).0, theatre.at('E', 36, 13).1, &[]);
    let (ben_r, ben_c) = theatre.nearest_free(theatre.at('A', 48, 27).0, theatre.at('A', 48, 27).1, &[]);
    let reinforcements = vec![
        // Commonwealth (enter via Alexandria).
        (1, UnitSpec::new("Polish (Carpathian) Brigade", allied, cw, UnitType::Infantry, 4, bde, 1, alex_r, alex_c)),
        (2, UnitSpec::new("7th Royal Tank Regt", allied, br, UnitType::Armor, 3, bde, 1, alex_r, alex_c)),
        (4, UnitSpec::new("3rd Kings Own Hussars", allied, br, UnitType::Armor, 3, bde, 1, alex_r, alex_c)),
        (6, UnitSpec::new("6th NZ Brigade", allied, cw, UnitType::Infantry, 4, bde, 1, alex_r, alex_c)),
        (14, UnitSpec::new("18th Australian Brigade", allied, cw, UnitType::Infantry, 4, bde, 1, alex_r, alex_c)),
        (15, UnitSpec::new("2nd Armoured Division", allied, br, UnitType::Armor, 8, div, 2, alex_r, alex_c)),
        (20, UnitSpec::new("22nd Guards Brigade", allied, br, UnitType::Infantry, 4, bde, 1, alex_r, alex_c)),
        (20, UnitSpec::new("9th Australian Division", allied, cw, UnitType::Infantry, 6, div, 1, alex_r, alex_c)),
        // Italian (enter via Benghazi).
        (12, UnitSpec::new("60th Sabratha Division", axis, ita, UnitType::Infantry, 5, div, -1, ben_r, ben_c)),
    ];

    Scenario {
        id: "compass-full".to_string(),
        name: "Italian Campaign (full map)".to_string(),
        turn_horizon: 20,
        start_year: 1940,
        start_month: 9,
        map: theatre.map,
        units,
        reinforcements,
        // §60's lorry tables are read for `graziani` and `campaign`; this scenario
        // keeps the engine's own allowance so its recorded games still replay.
        trucks: Vec::new(),
        rules: CampaignRules {
            turns_elapsed: 0,
            opening_initiative: Some((Side::Axis, 1)),
            ..CampaignRules::default()
        },
    }
    .rated()
}

/// §60's ports and formations, before any scenario decides what they are for.
/// Units are settled here, so any change to the ground has to be made first.
fn compass_base(mut theatre: Theatre) -> (Theatre, Vec<UnitSpec>) {
    let allied = Side::Allied;
    let axis = Side::Axis;
    let br = Nationality::British;
    let cw = Nationality::Commonwealth;
    let ita = Nationality::Italian;

    // Ports use the published §55.3 capacity/efficiency; Cairo is a city supply
    // source, not a port.
    theatre.published_port('A', 48, 27, axis, "Benghazi");
    theatre.published_port('B', 59, 25, axis, "Derna");
    theatre.published_port('C', 48, 7, axis, "Tobruk");
    theatre.published_port('C', 43, 21, axis, "Bardia");
    theatre.published_port('C', 40, 21, axis, "Sollum");
    theatre.published_port('D', 37, 14, allied, "Mersa Matruh");
    theatre.published_port('E', 36, 13, allied, "Alexandria");
    // §60: "Unlimited supplies in Cairo/Alexandria as per the rules".
    theatre.port('E', 17, 30, allied, "Cairo", 3000);

    // Starting formations (docs/data/compass-setup.md).
    let div = Organization::Division;
    let bde = Organization::Brigade;
    let units = vec![
        // Commonwealth (Western Desert Force).
        UnitSpec::new("7th Armoured Division", allied, br, UnitType::Armor, 8, div, 2, 0, 0),
        UnitSpec::new("4th Indian Division", allied, cw, UnitType::Infantry, 8, div, 1, 0, 0),
        UnitSpec::new("6th Australian Division", allied, cw, UnitType::Infantry, 6, div, 1, 0, 0),
        UnitSpec::new("2nd NZ Division", allied, cw, UnitType::Infantry, 6, div, 1, 0, 0),
        UnitSpec::new("WDF 7th Medium Arty", allied, br, UnitType::Artillery, 3, bde, 1, 0, 0),
        // Italian Tenth Army (west).
        UnitSpec::new("Maletti Division", axis, ita, UnitType::Motorized, 5, div, -2, 0, 0),
        UnitSpec::new("1st Libyan Division", axis, ita, UnitType::Infantry, 5, div, -2, 0, 0),
        UnitSpec::new("2nd Libyan Division", axis, ita, UnitType::Infantry, 5, div, -2, 0, 0),
        UnitSpec::new("1st CCNN Division", axis, ita, UnitType::Infantry, 4, div, 0, 0, 0),
        UnitSpec::new("63rd Cirene Division", axis, ita, UnitType::Infantry, 4, div, -1, 0, 0),
        UnitSpec::new("62nd Marmarica Division", axis, ita, UnitType::Infantry, 4, div, -1, 0, 0),
        UnitSpec::new("64th Catanzaro Division", axis, ita, UnitType::Infantry, 4, div, -1, 0, 0),
        UnitSpec::new("4th CCNN Division", axis, ita, UnitType::Infantry, 4, div, 0, 0, 0),
        // Garrisons.
        UnitSpec::new("Benghazi Garrison", axis, ita, UnitType::Infantry, 3, bde, -1, 0, 0),
        UnitSpec::new("Tobruk Garrison", axis, ita, UnitType::Infantry, 3, bde, 0, 0, 0),
        UnitSpec::new("Bardia Garrison", axis, ita, UnitType::Infantry, 3, bde, 0, 0, 0),
        UnitSpec::new("Derna Garrison", axis, ita, UnitType::Infantry, 2, bde, -1, 0, 0),
        UnitSpec::new("Mersa Matruh Garrison", allied, cw, UnitType::Infantry, 3, bde, 0, 0, 0),
    ];

    // Place each formation at its printed coordinate.
    let coords: [(&str, char, i16, i16); 18] = [
        ("7th Armoured Division", 'D', 36, 12),
        ("4th Indian Division", 'D', 36, 15),
        ("6th Australian Division", 'E', 14, 30),
        ("2nd NZ Division", 'E', 36, 13),
        ("WDF 7th Medium Arty", 'C', 39, 22),
        ("Maletti Division", 'C', 36, 17),
        ("1st Libyan Division", 'C', 40, 20),
        ("2nd Libyan Division", 'C', 39, 20),
        ("1st CCNN Division", 'C', 42, 18),
        ("63rd Cirene Division", 'C', 41, 20),
        ("62nd Marmarica Division", 'C', 39, 18),
        ("64th Catanzaro Division", 'C', 47, 7),
        ("4th CCNN Division", 'C', 45, 7),
        ("Benghazi Garrison", 'A', 48, 27),
        ("Tobruk Garrison", 'C', 48, 7),
        ("Bardia Garrison", 'C', 43, 21),
        ("Derna Garrison", 'B', 59, 25),
        ("Mersa Matruh Garrison", 'D', 37, 14),
    ];
    let mut units: Vec<UnitSpec> = units;
    for (name, sheet, cc, rr) in coords {
        let (r, c) = theatre.at(sheet, cc, rr);
        if let Some(spec) = units.iter_mut().find(|u| u.name == name) {
            spec.row = r;
            spec.col = c;
        }
    }

    // A printed hex can land in a transcription pocket — Alexandria's cell (E3613)
    // resolves to a one-hex island of land walled in by sea and swamp — so a unit
    // placed there can never move and is refused every week its plan names a
    // destination.
    settle(&theatre, &mut units);

    (theatre, units)
}

impl Scenario {
    /// Resolve published OB ratings with the whole roster in view, so a row
    /// belonging to a separately fielded sub-unit is not counted in its parent.
    pub(crate) fn rated(mut self) -> Self {
        crate::ob::apply_scenario(&mut self);
        self
    }

    /// Build the initial unit roster (ids 1..=N) without running any phases —
    /// used by the replay spectator to reconstruct unit positions from the log.
    pub fn initial_units(&self) -> Vec<crate::unit::Unit> {
        self.units
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                let hex = crate::map::Hex::from_offset(spec.row, spec.col);
                crate::unit::Unit::rated(
                    (i + 1) as crate::unit::UnitId,
                    &spec.name,
                    spec.side,
                    spec.nationality,
                    spec.kind,
                    spec.strength,
                    spec.organization,
                    spec.morale,
                    spec.aa,
                    spec.raw_off,
                    spec.raw_def,
                    hex,
                )
                .with_fuel_rate(spec.fuel_rate)
                .with_make_up(spec.ammo_rate, spec.infantry_toe, spec.battalions, spec.hq_toe)
                .with_barrage(spec.raw_barrage, spec.line_battalions)
            })
            .collect()
    }
}

// --- The later scenario groups (§61, §62, §63) ---------------------------
//
// These groups live only in the rulebook's deployment tables (docs/data/
// setup-pages.md maps them to scan leaves 79-86). Everything below was read off
// the page images, not the OCR, and transcribes at the engine's own granularity:
//
//   * one counter per *formation* the player orders — a division or a brigade.
//     A formation's assigned sub-units (AT/AA/artillery regiments, tank
//     battalions on loan from another formation) are folded into the parent,
//     because the engine's counters are formations and a battery does not get
//     an order of its own.
//   * pure headquarters counters are not modelled at all: the engine has no HQ
//     unit, and a division's HQ slice is already inside its division.
//   * strength, morale, AA and close-assault ratings are aggregated from the
//     published OB rows by `ob.rs`. The literals in the deployment tables are
//     fallback placeholders for the counters with no usable published row (see
//     `RULES-COVERAGE.md`). Where the print says a formation has been reduced
//     (Sabratha), its printed reduction wins.

/// Major-city hexes (docs/data/map-features.md) with the §25.12 level: Cairo
/// and Alexandria 3, every other city 2.
const MAJOR_CITIES: &[(char, i16, i16, u8)] = &[
    ('A', 48, 27, 2), // Benghazi
    ('C', 48, 7, 2),  // Tobruk
    ('C', 43, 21, 2), // Bardia
    ('E', 36, 13, 3), // Alexandria
    ('E', 37, 14, 3),
    ('E', 17, 30, 3), // Cairo
    ('E', 18, 29, 3),
    ('E', 18, 30, 3),
    ('E', 19, 30, 3),
    ('E', 19, 31, 3),
    ('E', 14, 30, 2), // Helwan
];

/// The full transcription, plus the origin every printed `sheet cc rr` is
/// measured from. All scenarios stand on the same map and convert a printed hex
/// the same way; they differ only in who holds what and where they stand.
struct Theatre {
    map: Map,
    min_row: i16,
    min_col: i16,
}

impl Theatre {
    fn new() -> Self {
        let (cells, min_row, min_col) = full_map_cells();
        let mut map = Map::from_axial_hexes(cells);
        add_full_map_roads(&mut map, min_row, min_col);
        let mut theatre = Theatre {
            map,
            min_row,
            min_col,
        };
        for &(sheet, cc, rr, level) in MAJOR_CITIES {
            let (row, col) = theatre.at(sheet, cc, rr);
            theatre.map.add_city(row, col, level);
        }
        theatre
    }

    /// Printed `sheet cc rr` -> normalized offset (row, col).
    fn at(&self, sheet: char, cc: i16, rr: i16) -> (i16, i16) {
        let t = match sheet {
            'A' => 0,
            'B' => 33,
            'C' => 66,
            'D' => 99,
            'E' => 132,
            _ => 0,
        };
        let q = cc;
        let r = rr + t - (cc + 1) / 2;
        let (row, col) = Hex::new(q, r).to_offset();
        (row - self.min_row, col - self.min_col)
    }

    /// Fortify every land hex adjacent to a printed one (§62.5, §63.75).
    fn fortify_around(&mut self, sheet: char, cc: i16, rr: i16, level: u8) {
        let (row, col) = self.at(sheet, cc, rr);
        for hex in Hex::from_offset(row, col).neighbors() {
            if self.map.standable(hex) {
                self.map.add_fort(hex, level);
            }
        }
    }

    /// A port: the place is fixed, who holds it is the scenario's business.
    fn port(&mut self, sheet: char, cc: i16, rr: i16, side: Side, name: &str, capacity: u32) {
        let (row, col) = self.at(sheet, cc, rr);
        self.map.add_depot(row, col, side, name, capacity);
    }

    /// A port with its published §55.3 capacity and maximum efficiency. The
    /// chart's tonnage is per Operations Stage; the engine stocks depots once a
    /// week, so three stages make the weekly capacity.
    fn published_port(&mut self, sheet: char, cc: i16, rr: i16, side: Side, name: &str) {
        let chart_name = match name {
            // The off-map Tripoli holding box is represented by Ras el Ali.
            "Ras el Ali (Tripoli base)" => "Tripoli",
            _ => name,
        };
        let (_, efficiency, _, _, tons) = crate::charts::port_capacity(chart_name)
            .unwrap_or_else(|| panic!("{name} has no §55.3 port-capacity entry"));
        let (row, col) = self.at(sheet, cc, rr);
        self.map
            .add_port(row, col, side, name, tons * 3, efficiency);
    }

    fn objective(&mut self, sheet: char, cc: i16, rr: i16, name: &str) {
        let (row, col) = self.at(sheet, cc, rr);
        self.map.add_objective(row, col, name);
    }

    /// The printed hex when a unit can stand there and still leave it, else the
    /// nearest one it can.
    ///
    /// Deployments print "within one hex of ...", "any hex in Cairo" and whole
    /// clusters at one settlement, and the engine puts one unit in a hex. A
    /// cluster therefore spills onto the free ground nearest its printed hex —
    /// deterministically, because a scenario that came out different run to run
    /// would orphan every record built on it.
    ///
    /// Wanting an exit is not decoration: the transcription resolves ambiguous
    /// cells beside the sea to Sea, which leaves one-hex land pockets along the
    /// coast — Alexandria's printed cell is one — and a unit parked in a pocket
    /// has no legal move, so it is refused every week its plan names one.
    fn nearest_free(&self, row: i16, col: i16, taken: &[Hex]) -> (i16, i16) {
        let anchor = Hex::from_offset(row, col);
        let own_in_ring = |h: Hex, with_exit: bool| {
            let here = self.can_stand(h, taken);
            here && (!with_exit || self.has_exit(h, taken))
        };
        if own_in_ring(anchor, true) {
            return (row, col);
        }
        let mut seen = vec![anchor];
        let mut frontier = vec![anchor];
        let mut fallback: Option<Hex> = None;
        for ring in 0..4 {
            let mut next = Vec::new();
            for h in &frontier {
                for n in h.neighbors() {
                    if !seen.contains(&n) {
                        seen.push(n);
                        next.push(n);
                    }
                }
            }
            let mut free: Vec<Hex> = next
                .iter()
                .copied()
                .filter(|&h| own_in_ring(h, true))
                .collect();
            free.sort_by_key(|h| h.to_offset());
            if let Some(first) = free.first() {
                return first.to_offset();
            }
            // Every ring is searched for an exit before one without is accepted,
            // and only as a last resort.
            if ring == 3 && fallback.is_none() {
                let mut plain: Vec<Hex> = seen.iter().copied().filter(|&h| self.can_stand(h, taken)).collect();
                plain.sort_by_key(|h| h.to_offset());
                fallback = plain.first().copied();
            }
            frontier = next;
        }
        fallback
            .map(|h| h.to_offset())
            .unwrap_or((row, col))
    }

    /// Can a unit stand on this hex at all?
    fn can_stand(&self, hex: Hex, taken: &[Hex]) -> bool {
        !taken.contains(&hex) && self.map.standable(hex)
    }

    /// Is there anywhere to go from this hex?
    fn has_exit(&self, hex: Hex, taken: &[Hex]) -> bool {
        hex.neighbors().iter().any(|&n| self.can_stand(n, taken))
    }

    /// A hex a unit can both stand on and leave. Used to settle rosters that are
    /// placed at printed hexes directly rather than through [`deploy`].
    fn standable(&self, hex: Hex, others: &[Hex]) -> bool {
        self.can_stand(hex, others) && self.has_exit(hex, others)
    }
}

/// One line of a printed deployment: the formation, the hex it is printed on,
/// and what the engine needs to give it an order.
struct Deployed {
    name: &'static str,
    side: Side,
    nationality: Nationality,
    kind: UnitType,
    strength: u8,
    organization: Organization,
    morale: i8,
    sheet: char,
    cc: i16,
    rr: i16,
}

fn deploy(theatre: &Theatre, table: &[Deployed]) -> Vec<UnitSpec> {
    let mut taken: Vec<Hex> = Vec::new();
    let mut units: Vec<UnitSpec> = table
        .iter()
        .map(|d| {
            let (row, col) = theatre.at(d.sheet, d.cc, d.rr);
            let (row, col) = theatre.nearest_free(row, col, &taken);
            taken.push(Hex::from_offset(row, col));
            UnitSpec::new(
                d.name,
                d.side,
                d.nationality,
                d.kind,
                d.strength,
                d.organization,
                d.morale,
                row,
                col,
            )
        })
        .collect();
    settle(theatre, &mut units);
    units
}

/// Nothing may start the game without a legal move.
///
/// A cluster spills onto the ground nearest its printed hex, and along this coast
/// that ground is often a one-hex pocket between the sea and a swamp. Units are
/// placed one after another, so the last to arrive can take the only way out of
/// an earlier one's hex. Any unit left with nowhere to go is moved to the nearest
/// hex that has a free exit, and the pass repeats because each move is a new
/// neighbour for someone else.
fn settle(theatre: &Theatre, units: &mut [UnitSpec]) {
    for _ in 0..units.len() {
        let taken: Vec<Hex> = units
            .iter()
            .map(|u| Hex::from_offset(u.row, u.col))
            .collect();
        let mut moved = false;
        for i in 0..units.len() {
            let here = Hex::from_offset(units[i].row, units[i].col);
            let others: Vec<Hex> = taken
                .iter()
                .enumerate()
                .filter(|(j, h)| *j != i && **h != here)
                .map(|(_, h)| *h)
                .collect();
            if theatre.standable(here, &others) {
                continue;
            }
            let (row, col) = theatre.nearest_free(units[i].row, units[i].col, &others);
            if (row, col) != (units[i].row, units[i].col) {
                units[i].row = row;
                units[i].col = col;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

/// Scenario Group Two, The Desert Fox (§61): Rommel's arrival, the race for
/// Tobruk, Brevity and Battleaxe. GT26 OS3 to GT38 OS3 — March to June 1941.
///
/// Two placements are stand-ins the rulebook does not need and this engine does:
/// the Tripoli holding box is off the map, so the divisions printed as being in
/// Tripoli stand at the western edge of the map (Marble Arch / Ras el Ali), and
/// the refitting 7th Armoured Division, which §61.38 releases to the player only
/// once its tanks are repaired, arrives as a reinforcement on GT3 instead.
pub fn desert_fox_scenario() -> Scenario {
    let DesertFox {
        mut theatre,
        units,
        reinforcements,
        trucks,
    } = desert_fox_base(Theatre::opened());

    // §61.8: whoever holds Tobruk wins the Race for Tobruk; Bardia is what turns
    // a win into a decisive one, and Benghazi-Tobruk-Bardia plus two places in
    // Egypt is the strategic victory. The objective list is that sentence.
    theatre.objective('C', 48, 7, "Tobruk");
    theatre.objective('C', 43, 21, "Bardia");
    theatre.objective('A', 48, 27, "Benghazi");
    theatre.objective('C', 40, 21, "Sollum");
    theatre.objective('C', 41, 31, "Sidi Barrani");

    Scenario {
        id: "desert-fox".to_string(),
        name: "The Desert Fox (§61)".to_string(),
        turn_horizon: 13,
        start_year: 1941,
        start_month: 3,
        map: theatre.map,
        units,
        reinforcements,
        trucks,
        rules: CampaignRules {
            turns_elapsed: 25,
            opening_initiative: Some((Side::Axis, 27)),
            ..CampaignRules::default()
        },
    }
    .rated()
}

/// §61's ports, formations and lorries, shared with the campaign that opens on them.
struct DesertFox {
    theatre: Theatre,
    units: Vec<UnitSpec>,
    reinforcements: Vec<(u32, UnitSpec)>,
    trucks: Vec<(Side, u32)>,
}

fn desert_fox_base(mut theatre: Theatre) -> DesertFox {
    theatre.published_port('A', 48, 27, Side::Allied, "Benghazi");
    theatre.published_port('B', 59, 25, Side::Allied, "Derna");
    theatre.published_port('C', 48, 7, Side::Allied, "Tobruk");
    theatre.published_port('C', 43, 21, Side::Allied, "Bardia");
    theatre.published_port('C', 40, 21, Side::Allied, "Sollum");
    theatre.published_port('D', 37, 14, Side::Allied, "Mersa Matruh");
    theatre.published_port('E', 36, 13, Side::Allied, "Alexandria");
    // §61.44: the Axis dumps "may be placed at any hex between El Agheila and
    // Nofilia", and their base is the Tripoli holding box, which is off the map
    // — so the base becomes the nearest on-map port, Ras el Ali.
    theatre.published_port('A', 20, 10, Side::Axis, "Ras el Ali (Tripoli base)");
    for (sheet, cc, rr) in [('A', 18, 16), ('A', 21, 10), ('A', 27, 3)] {
        theatre.port(sheet, cc, rr, Side::Axis, "Axis dump", 100);
    }
    // §61.36: the Commonwealth player's nine dumps "may be placed at any of the
    // following locations ... All Dumps must be placed." The print leaves the
    // choice of which nine to the player; every candidate place is a dump here.
    for (sheet, cc, rr, name) in [
        ('B', 40, 4, "Msus"),
        ('B', 54, 7, "Tecnis"),
        ('B', 55, 26, "Martuba"),
        ('B', 49, 21, "Mechili"),
        ('B', 52, 29, "Timimi"),
        ('A', 37, 29, "El Magrun"),
        ('B', 55, 4, "Barce"),
        ('A', 20, 21, "Mersa Brega"),
        ('A', 26, 29, "Agadabia"),
        ('B', 55, 1, "Tocra"),
        ('A', 39, 33, "Sceledima"),
        // §61.36: "Cairo and Alexandria each contain two regular supply units".
        ('E', 17, 30, "Cairo"),
        ('E', 37, 14, "Alexandria"),
    ] {
        theatre.port(sheet, cc, rr, Side::Allied, name, 100);
    }

    let (al, ax) = (Side::Allied, Side::Axis);
    let (br, cw, ger, ita) = (
        Nationality::British,
        Nationality::Commonwealth,
        Nationality::German,
        Nationality::Italian,
    );
    let (div, bde, bn, coy) = (
        Organization::Division,
        Organization::Brigade,
        Organization::Battalion,
        Organization::Company,
    );
    let (arm, mot, inf, art) = (
        UnitType::Armor,
        UnitType::Motorized,
        UnitType::Infantry,
        UnitType::Artillery,
    );

    let units = deploy(
        &theatre,
        &[
            // §61.31 Commonwealth land forces, at the hexes printed.
            Deployed { name: "3rd Armoured Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'A', cc: 20, rr: 22 },
            Deployed { name: "2nd Support Group", side: al, nationality: br, kind: mot, strength: 4, organization: bde, morale: 0, sheet: 'A', cc: 20, rr: 21 },
            Deployed { name: "3rd Indian Motor Bde", side: al, nationality: cw, kind: mot, strength: 4, organization: bde, morale: 0, sheet: 'C', cc: 45, rr: 7 },
            Deployed { name: "1st Free French Motor Coy", side: al, nationality: cw, kind: mot, strength: 1, organization: coy, morale: 0, sheet: 'B', cc: 40, rr: 4 },
            // The triangle Tocra (B5501) — Er Regima (A4830) — Benghazi.
            Deployed { name: "24th Australian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'A', cc: 48, rr: 30 },
            Deployed { name: "20th Australian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'B', cc: 55, rr: 1 },
            Deployed { name: "Tobruk Fortress (26th Aus Bde)", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 48, rr: 7 },
            Deployed { name: "Layforce", side: al, nationality: br, kind: inf, strength: 1, organization: coy, morale: 1, sheet: 'E', cc: 36, rr: 13 },
            Deployed { name: "22nd Guards Bde", side: al, nationality: br, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'E', cc: 36, rr: 13 },
            Deployed { name: "64th Medium Arty", side: al, nationality: br, kind: art, strength: 3, organization: bn, morale: 1, sheet: 'E', cc: 17, rr: 30 },
            Deployed { name: "Mersa Matruh Garrison", side: al, nationality: br, kind: inf, strength: 3, organization: bde, morale: 0, sheet: 'D', cc: 37, rr: 14 },
            Deployed { name: "Polish Bde (Cairo)", side: al, nationality: cw, kind: inf, strength: 4, organization: bde, morale: 0, sheet: 'E', cc: 17, rr: 30 },
            // §61.41 Axis land forces. The German formations are the ones the
            // Axis reinforcement schedule (§4.43b) has arrived by GT26 OS3:
            // 5th Light Division's regiments, its recce and engineers, and the
            // 300 Oasis companies. They are placed within one hex of El Agheila.
            Deployed { name: "5th Light Division", side: ax, nationality: ger, kind: mot, strength: 7, organization: div, morale: 1, sheet: 'A', cc: 18, rr: 16 },
            Deployed { name: "3rd Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'A', cc: 18, rr: 16 },
            Deployed { name: "200th Engineer Bn", side: ax, nationality: ger, kind: inf, strength: 2, organization: bn, morale: 0, sheet: 'A', cc: 18, rr: 16 },
            Deployed { name: "Ariete Division", side: ax, nationality: ita, kind: arm, strength: 6, organization: div, morale: 0, sheet: 'A', cc: 18, rr: 16 },
            Deployed { name: "Pavia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'A', cc: 20, rr: 10 },
            Deployed { name: "Bologna Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'A', cc: 22, rr: 8 },
            Deployed { name: "Brescia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'A', cc: 24, rr: 6 },
            Deployed { name: "Savona Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'A', cc: 27, rr: 3 },
            // The Tripoli box, the nearest on-map hex to it.
            Deployed { name: "Trento Division", side: ax, nationality: ita, kind: mot, strength: 6, organization: div, morale: -1, sheet: 'A', cc: 21, rr: 9 },
            Deployed { name: "Sabratha Division (reduced)", side: ax, nationality: ita, kind: inf, strength: 2, organization: div, morale: -2, sheet: 'A', cc: 22, rr: 9 },
            Deployed { name: "XXI Corps Arty", side: ax, nationality: ita, kind: art, strength: 4, organization: bde, morale: -1, sheet: 'A', cc: 23, rr: 9 },
        ],
    );

    // Not encoded: the LRDG's single unit at Jalo (B0513) and the two companies
    // of the German 300th Oasis Bn at Maaten Groter (A1318) and Magadah (A0817).
    // They are deep-desert raiders, and this engine has no raid mechanic and
    // supplies a unit only by tracing to a depot — dropped in as ordinary
    // counters they would wither inside a week and read as a design flaw.

    // §61.38: the 7th Armoured Division is refitting in Alexandria and its tanks
    // may not be released until 75% repaired, so it joins after the opening.
    let (alex_r, alex_c) = theatre.at('E', 36, 13);
    let reinforcements = vec![(
        3,
        UnitSpec::new("7th Armoured Division", al, br, arm, 8, div, 2, alex_r, alex_c),
    )];

    // §61.35 and §61.43: the lorries each side has for delivery, light + medium +
    // heavy. The Commonwealth total is both tables; the Axis is the Italian first
    // and second/third line (the German first-line lorries come with their units).
    let trucks = vec![(Side::Allied, 45 + 100 + 25 + 25 + 175 + 35), (Side::Axis, 45 + 220 + 50 + 95 + 280 + 50)];

    DesertFox {
        theatre,
        units,
        reinforcements,
        trucks,
    }
}

/// Scenario Group Three, Operation Crusader (§62): the winter offensive that
/// relieved Tobruk. GT57 OS3 to GT65 OS1 — 8 turns, November 1941 to January
/// 1942. Every Commonwealth deployment is printed "within 1 hex of" its hex.
pub fn crusader_scenario() -> Scenario {
    let mut theatre = Theatre::opened();
    // §62.5.
    theatre.fortify_around('C', 43, 21, 1);
    theatre.fortify_around('C', 48, 7, 2);
    theatre.published_port('A', 48, 27, Side::Axis, "Benghazi");
    theatre.published_port('B', 59, 25, Side::Axis, "Derna");
    theatre.published_port('C', 48, 7, Side::Allied, "Tobruk");
    theatre.published_port('C', 43, 21, Side::Axis, "Bardia");
    theatre.published_port('C', 40, 21, Side::Axis, "Sollum");
    theatre.published_port('D', 37, 14, Side::Allied, "Mersa Matruh");
    theatre.published_port('E', 36, 13, Side::Allied, "Alexandria");
    // §62.35 Commonwealth dumps, at the printed places; §62.45 Axis dumps.
    theatre.port('C', 41, 31, Side::Allied, "Sidi Barrani dump", 500);
    theatre.port('C', 10, 14, Side::Allied, "Giarabub dump", 200);
    theatre.port('C', 30, 29, Side::Allied, "Bir Khansa dump", 200);
    // §62.35: "In addition, the Allied Player receives dumps at Oxford Circus
    // (C3532), Bir al Sheferzen (C3419), Sidi Suleiman (C3721) and any two
    // locations on game map section D and any one location on game map section
    // C. Only four of these six dumps are active." Every one is a depot here.
    theatre.port('C', 35, 32, Side::Allied, "Oxford Circus dump", 100);
    theatre.port('C', 34, 19, Side::Allied, "Bir al Sheferzen dump", 100);
    theatre.port('C', 37, 21, Side::Allied, "Sidi Suleiman dump", 100);
    theatre.port('D', 34, 18, Side::Allied, "Sidi Haneish dump", 100);
    theatre.port('D', 35, 20, Side::Allied, "Maaten Baggush dump", 100);
    theatre.port('C', 44, 9, Side::Allied, "Sidi Rezegh dump", 100);
    theatre.port('A', 27, 3, Side::Axis, "Nofilia dump", 100);
    theatre.port('A', 18, 16, Side::Axis, "El Agheila dump", 100);
    theatre.port('B', 49, 21, Side::Axis, "Mechili dump", 100);

    // §62.8 scores control of named places rather than naming a single winner,
    // so the objective list is that table — including both Halfaya Pass hexes.
    for (sheet, cc, rr, name) in [
        ('C', 48, 7, "Tobruk"),
        ('C', 43, 21, "Bardia"),
        ('C', 40, 21, "Sollum"),
        ('C', 39, 22, "Halfaya Pass (west)"),
        ('C', 38, 21, "Halfaya Pass (east)"),
        ('C', 30, 19, "Fort Maddelena"),
        ('C', 41, 31, "Sidi Barrani"),
        ('C', 10, 14, "Giarabub"),
        ('C', 1, 27, "Siwa"),
        ('C', 40, 20, "Fort Capuzzo"),
    ] {
        theatre.objective(sheet, cc, rr, name);
    }

    let (al, ax) = (Side::Allied, Side::Axis);
    let (br, cw, ger, ita) = (
        Nationality::British,
        Nationality::Commonwealth,
        Nationality::German,
        Nationality::Italian,
    );
    let (div, bde, bn) = (
        Organization::Division,
        Organization::Brigade,
        Organization::Battalion,
    );
    let (arm, mot, inf, art) = (
        UnitType::Armor,
        UnitType::Motorized,
        UnitType::Infantry,
        UnitType::Artillery,
    );

    let units = deploy(
        &theatre,
        &[
            // §62.31 Commonwealth forces, each within one hex of its hex.
            Deployed { name: "32nd Army Tank Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 48, rr: 7 },
            Deployed { name: "Polish Carpathian Bde", side: al, nationality: cw, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'C', cc: 48, rr: 7 },
            Deployed { name: "70th Infantry Division", side: al, nationality: br, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'C', cc: 48, rr: 7 },
            Deployed { name: "7th Armoured Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 41, rr: 11 },
            Deployed { name: "Kings Dragoon Gds", side: al, nationality: br, kind: mot, strength: 3, organization: bde, morale: 1, sheet: 'C', cc: 41, rr: 31 },
            Deployed { name: "4th South African Armd Car Bn", side: al, nationality: cw, kind: mot, strength: 2, organization: bn, morale: 0, sheet: 'C', cc: 38, rr: 14 },
            Deployed { name: "4th Armoured Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 38, rr: 14 },
            Deployed { name: "11th Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 0, sheet: 'C', cc: 38, rr: 23 },
            Deployed { name: "Central India Horse", side: al, nationality: cw, kind: mot, strength: 2, organization: bn, morale: 0, sheet: 'C', cc: 37, rr: 21 },
                        Deployed { name: "7th Support Group", side: al, nationality: br, kind: mot, strength: 4, organization: bde, morale: 1, sheet: 'C', cc: 36, rr: 14 },
                        Deployed { name: "2nd South African Division", side: al, nationality: cw, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'C', cc: 35, rr: 32 },
            Deployed { name: "1st Army Tank Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 35, rr: 21 },
            Deployed { name: "Corps Medium Arty", side: al, nationality: br, kind: art, strength: 4, organization: bde, morale: 1, sheet: 'C', cc: 35, rr: 30 },
            Deployed { name: "7th Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 0, sheet: 'C', cc: 34, rr: 19 },
            Deployed { name: "5th Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 0, sheet: 'C', cc: 34, rr: 26 },
            Deployed { name: "11th Hussars", side: al, nationality: br, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'C', cc: 34, rr: 10 },
            Deployed { name: "2nd New Zealand Division", side: al, nationality: cw, kind: inf, strength: 7, organization: div, morale: 2, sheet: 'C', cc: 33, rr: 18 },
            Deployed { name: "22nd Armoured Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 32, rr: 12 },
            Deployed { name: "1st South African Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 31, rr: 11 },
            Deployed { name: "22nd Guards Bde", side: al, nationality: br, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 30, rr: 15 },
            Deployed { name: "5th South African Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'C', cc: 27, rr: 12 },
            Deployed { name: "29th Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 0, sheet: 'C', cc: 10, rr: 14 },
            Deployed { name: "2nd South African Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'D', cc: 37, rr: 14 },
            // §62.41 Axis forces.
            Deployed { name: "33rd Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'C', cc: 40, rr: 14 },
            Deployed { name: "3rd Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'C', cc: 40, rr: 15 },
            Deployed { name: "Ariete Division", side: ax, nationality: ita, kind: arm, strength: 6, organization: div, morale: 0, sheet: 'C', cc: 41, rr: 8 },
            Deployed { name: "21st Panzer Division", side: ax, nationality: ger, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'C', cc: 42, rr: 16 },
            Deployed { name: "Corps Arty (12 Pav, 27 Bre)", side: ax, nationality: ita, kind: art, strength: 3, organization: bde, morale: -1, sheet: 'C', cc: 43, rr: 6 },
            Deployed { name: "RECAM", side: ax, nationality: ita, kind: mot, strength: 2, organization: bn, morale: 0, sheet: 'C', cc: 44, rr: 6 },
            Deployed { name: "Pavia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'C', cc: 44, rr: 7 },
            Deployed { name: "155th Rifle Regt (90 Le)", side: ax, nationality: ger, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'C', cc: 44, rr: 8 },
            Deployed { name: "361st Afrika Regt (90 Le)", side: ax, nationality: ger, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'C', cc: 44, rr: 11 },
            Deployed { name: "XXI Corps Arty", side: ax, nationality: ita, kind: art, strength: 4, organization: bde, morale: -1, sheet: 'C', cc: 45, rr: 7 },
            Deployed { name: "Trento Division", side: ax, nationality: ita, kind: mot, strength: 6, organization: div, morale: -1, sheet: 'C', cc: 46, rr: 6 },
            Deployed { name: "Bologna Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'C', cc: 46, rr: 8 },
                        Deployed { name: "15th Panzer Division", side: ax, nationality: ger, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'C', cc: 46, rr: 13 },
                        Deployed { name: "200th Rifle Regt", side: ax, nationality: ger, kind: mot, strength: 4, organization: bde, morale: 2, sheet: 'C', cc: 46, rr: 10 },
            Deployed { name: "Brescia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'C', cc: 48, rr: 4 },
            // "Divided approximately equally amongst B4432, C4303 and C4102" —
            // one division, one counter, so it stands at the middle of the three.
            Deployed { name: "Trieste Division", side: ax, nationality: ita, kind: mot, strength: 6, organization: div, morale: -1, sheet: 'C', cc: 43, rr: 3 },
            // The triangle C3916 — Sidi Omar (C3618) — C3922.
            Deployed { name: "Savona Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'C', cc: 36, rr: 18 },
            // §62.41: I/104 sets up with Savona in the triangle around Sidi Omar.
            Deployed { name: "I/104 Schutzen Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 2, sheet: 'C', cc: 36, rr: 18 },
            Deployed { name: "Bardia Garrison", side: ax, nationality: ita, kind: inf, strength: 4, organization: bde, morale: -1, sheet: 'C', cc: 43, rr: 21 },
        ],
    );

    // §62.34 and §62.44: the printed lorry counts, light + medium + heavy.
    let trucks = vec![
        (Side::Allied, 150 + 400 + 150),
        (Side::Axis, (45 + 120 + 20) + (20 + 35 + 10) + (20 + 25 + 10) + (15 + 20 + 10) + (30 + 60)),
    ];

    Scenario {
        id: "crusader".to_string(),
        name: "Operation Crusader (§62)".to_string(),
        turn_horizon: 8,
        start_year: 1941,
        start_month: 11,
        map: theatre.map,
        units,
        reinforcements: Vec::new(),
        trucks,
        rules: CampaignRules {
            turns_elapsed: 56,
            opening_initiative: Some((Side::Allied, 57)),
            ..CampaignRules::default()
        },
    }
    .rated()
}

/// Scenario Group Four, El Alamein (§63), played as "The Last Chance": the
/// Axis has one week to break the Alamein line and reach Alexandria, extended to
/// the group's printed 10-turn span (GT102 to GT111, October to November 1942).
///
/// §63.9's condition is a single sentence — the Axis wins a strategic victory by
/// occupying at least one hex of Alexandria — so Alexandria's two printed hexes
/// are the objectives. The engine scores objective control, not the printed
/// TOE-point tiebreak that decides a tactical victory.
///
/// Superseded by `last-chance` and `long-retreat`, which are the two scenarios
/// the group actually prints. It stays loadable under its old id and uses the
/// same opened coast as the listed scenarios.
pub fn el_alamein_scenario() -> Scenario {
    let (mut theatre, units, trucks) = alamein_base(Theatre::opened());
    theatre.objective('E', 36, 13, "Alexandria");
    theatre.objective('E', 37, 14, "Alexandria");

    Scenario {
        id: "el-alamein".to_string(),
        name: "El Alamein (§63, The Last Chance)".to_string(),
        turn_horizon: 10,
        start_year: 1942,
        start_month: 10,
        map: theatre.map,
        units,
        reinforcements: Vec::new(),
        trucks,
        rules: CampaignRules {
            turns_elapsed: 101,
            opening_initiative: Some((Side::Axis, 102)),
            ..CampaignRules::default()
        },
    }
    .rated()
}

/// §63's ports, formations and lorries, shared by every scenario of the group.
fn alamein_base(mut theatre: Theatre) -> (Theatre, Vec<UnitSpec>, Vec<(Side, u32)>) {
    // §63.75. Its three forts around Bardia are the Axis player's to place
    // (CNA-83).
    theatre.fortify_around('C', 48, 7, 1);
    theatre.published_port('A', 48, 27, Side::Axis, "Benghazi");
    theatre.published_port('B', 59, 25, Side::Axis, "Derna");
    theatre.published_port('C', 48, 7, Side::Axis, "Tobruk");
    theatre.published_port('C', 43, 21, Side::Axis, "Bardia");
    theatre.published_port('C', 40, 21, Side::Axis, "Sollum");
    theatre.published_port('D', 37, 14, Side::Axis, "Mersa Matruh");
    theatre.published_port('E', 36, 13, Side::Allied, "Alexandria");
    // §63.35: "One dump each must be placed at el Alamein, E2805, and E2403";
    // §63.45 gives the Axis dumps by name and leaves the rest to the player, so
    // the free ones sit behind the Axis line, not on it.
    theatre.port('E', 30, 2, Side::Allied, "Alamein dump", 100);
    theatre.port('E', 28, 5, Side::Allied, "E2805 dump", 100);
    theatre.port('E', 24, 3, Side::Allied, "E2403 dump", 100);
    theatre.port('D', 33, 28, Side::Axis, "Ghazal dump", 100);
    theatre.port('D', 28, 30, Side::Axis, "Map D dump", 100);
    theatre.port('D', 24, 30, Side::Axis, "Map D dump", 100);

    let (al, ax) = (Side::Allied, Side::Axis);
    let (br, cw, ger, ita) = (
        Nationality::British,
        Nationality::Commonwealth,
        Nationality::German,
        Nationality::Italian,
    );
    let (div, bde, bn) = (
        Organization::Division,
        Organization::Brigade,
        Organization::Battalion,
    );
    let (arm, mot, inf, art) = (
        UnitType::Armor,
        UnitType::Motorized,
        UnitType::Infantry,
        UnitType::Artillery,
    );

    let units = deploy(
        &theatre,
        &[
            // §63.31 Commonwealth land forces.
            Deployed { name: "9th Australian Division", side: al, nationality: cw, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'E', cc: 31, rr: 1 },
            Deployed { name: "24th Australian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'E', cc: 30, rr: 1 },
            Deployed { name: "51st Highland Division", side: al, nationality: br, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'D', cc: 30, rr: 33 },
            Deployed { name: "2nd New Zealand Division", side: al, nationality: cw, kind: inf, strength: 7, organization: div, morale: 2, sheet: 'E', cc: 29, rr: 1 },
            Deployed { name: "1st South African Division", side: al, nationality: cw, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'E', cc: 28, rr: 1 },
            Deployed { name: "5th Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'E', cc: 27, rr: 1 },
            Deployed { name: "161st Indian Motor Bde", side: al, nationality: cw, kind: mot, strength: 5, organization: bde, morale: 1, sheet: 'E', cc: 26, rr: 1 },
            Deployed { name: "50th Northumberland Division", side: al, nationality: br, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'E', cc: 25, rr: 1 },
            Deployed { name: "7th Armoured Division", side: al, nationality: br, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'E', cc: 23, rr: 2 },
            Deployed { name: "1st Armoured Division", side: al, nationality: br, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'E', cc: 30, rr: 5 },
            Deployed { name: "10th Armoured Division", side: al, nationality: br, kind: arm, strength: 8, organization: div, morale: 1, sheet: 'E', cc: 28, rr: 5 },
            Deployed { name: "8th Armoured Division", side: al, nationality: br, kind: arm, strength: 8, organization: div, morale: 1, sheet: 'E', cc: 30, rr: 7 },
            Deployed { name: "1st Army Tank Bde", side: al, nationality: br, kind: arm, strength: 5, organization: bde, morale: 1, sheet: 'E', cc: 29, rr: 4 },
            Deployed { name: "44th Home Counties Division", side: al, nationality: br, kind: inf, strength: 7, organization: div, morale: 0, sheet: 'E', cc: 24, rr: 1 },
            Deployed { name: "1st Free French Bde", side: al, nationality: cw, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'E', cc: 24, rr: 3 },
            Deployed { name: "2nd Free French Bde", side: al, nationality: cw, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'E', cc: 24, rr: 3 },
            Deployed { name: "21st Indian Bde", side: al, nationality: cw, kind: inf, strength: 5, organization: bde, morale: 1, sheet: 'E', cc: 22, rr: 1 },
            Deployed { name: "Alamein AA Group", side: al, nationality: br, kind: art, strength: 3, organization: bde, morale: 0, sheet: 'E', cc: 30, rr: 2 },
            // §63.41 Axis land forces.
            Deployed { name: "90th Light Division", side: ax, nationality: ger, kind: mot, strength: 7, organization: div, morale: 1, sheet: 'D', cc: 33, rr: 28 },
            Deployed { name: "15th Panzer Division", side: ax, nationality: ger, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'D', cc: 31, rr: 32 },
            Deployed { name: "164th Light Division", side: ax, nationality: ger, kind: inf, strength: 7, organization: div, morale: 1, sheet: 'D', cc: 30, rr: 32 },
            Deployed { name: "3rd Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'D', cc: 29, rr: 31 },
            Deployed { name: "21st Panzer Division", side: ax, nationality: ger, kind: arm, strength: 8, organization: div, morale: 2, sheet: 'D', cc: 28, rr: 31 },
            Deployed { name: "Ramcke Bde", side: ax, nationality: ger, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'D', cc: 27, rr: 33 },
            Deployed { name: "104th Rifle Regt", side: ax, nationality: ger, kind: inf, strength: 4, organization: bde, morale: 1, sheet: 'D', cc: 26, rr: 30 },
            Deployed { name: "33rd Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'D', cc: 25, rr: 32 },
            Deployed { name: "580th Aufklarungs Bn", side: ax, nationality: ger, kind: mot, strength: 2, organization: bn, morale: 1, sheet: 'D', cc: 24, rr: 31 },
            Deployed { name: "136th GGFF Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'D', cc: 33, rr: 27 },
            Deployed { name: "101st Trieste Division", side: ax, nationality: ita, kind: mot, strength: 6, organization: div, morale: -1, sheet: 'D', cc: 33, rr: 26 },
            Deployed { name: "16th Pistoia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'D', cc: 33, rr: 25 },
            Deployed { name: "133rd Littorio Division", side: ax, nationality: ita, kind: arm, strength: 6, organization: div, morale: -1, sheet: 'D', cc: 32, rr: 32 },
            // Printed at E3133, which is behind the Allied line and 37 hexes from
            // the nearest Axis depot: kept where the print puts it, so this is the
            // one Axis counter the supply model cannot feed. A supply element
            // (which the engine has no counter for) is what fed it in the game.
            Deployed { name: "12th Bersaglieri Regt", side: ax, nationality: ita, kind: mot, strength: 2, organization: bn, morale: 0, sheet: 'E', cc: 31, rr: 33 },
            Deployed { name: "102nd Trento Division", side: ax, nationality: ita, kind: inf, strength: 6, organization: div, morale: -1, sheet: 'D', cc: 29, rr: 33 },
            Deployed { name: "7th Bersaglieri Regt", side: ax, nationality: ita, kind: mot, strength: 2, organization: bn, morale: 0, sheet: 'D', cc: 29, rr: 32 },
            Deployed { name: "25th Bologna Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'D', cc: 28, rr: 33 },
            Deployed { name: "27th Brescia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'D', cc: 27, rr: 32 },
            Deployed { name: "132nd Ariete Division", side: ax, nationality: ita, kind: arm, strength: 6, organization: div, morale: 0, sheet: 'D', cc: 26, rr: 32 },
            Deployed { name: "185th Folgore Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: 0, sheet: 'D', cc: 25, rr: 33 },
            Deployed { name: "17th Pavia Division", side: ax, nationality: ita, kind: inf, strength: 5, organization: div, morale: -1, sheet: 'D', cc: 24, rr: 32 },
            // "Anywhere on Map D": the Italian corps artillery, which the print
            // places freely rather than at a hex. It stands behind the line.
            Deployed { name: "Italian Corps Arty", side: ax, nationality: ita, kind: art, strength: 4, organization: bde, morale: -1, sheet: 'D', cc: 23, rr: 31 },
        ],
    );

    // §63.34 and §63.44: the printed lorry counts, light + medium + heavy.
    let trucks = vec![(Side::Allied, 200 + 725 + 225), (Side::Axis, 115 + 350 + 75 + 50 + 100)];

    (theatre, units, trucks)
}

impl Scenario {
    /// Look a scenario up by its stable id, for replaying a recorded game.
    ///
    /// The id — not the display name — is the contract: renaming a scenario must
    /// not orphan every record that used it.
    pub fn by_id(id: &str) -> Option<Scenario> {
        match id {
            "compass" => Some(default_scenario()),
            "compass-full" => Some(compass_scenario()),
            "desert-fox" => Some(desert_fox_scenario()),
            "crusader" => Some(crusader_scenario()),
            "el-alamein" => Some(el_alamein_scenario()),
            "graziani" => Some(graziani_scenario()),
            "last-chance" => Some(last_chance_scenario()),
            "long-retreat" => Some(long_retreat_scenario()),
            "campaign" => Some(campaign_scenario()),
            "campaign-rommel" => Some(campaign_rommel_scenario()),
            _ => None,
        }
    }

    /// The scenarios on offer: the teaching game, then the rulebook's own in the
    /// order it prints them. [`Scenario::by_id`] also knows the retired `el-alamein`.
    pub fn ids() -> &'static [&'static str] {
        &[
            "compass",
            "graziani",
            "compass-full",
            "desert-fox",
            "crusader",
            "last-chance",
            "long-retreat",
            "campaign",
            "campaign-rommel",
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many hexes carry a fort of each level, 1 then 2.
    fn forts(id: &str) -> (usize, usize) {
        let map = Scenario::by_id(id).unwrap().map;
        let at = |level| map.forts.iter().filter(|f| f.1 == level).count();
        (at(1), at(2))
    }

    #[test]
    fn scenarios_start_with_the_forts_the_print_fixes() {
        // §63.75 says four hexes adjacent to Tobruk.
        for id in ["last-chance", "long-retreat", "el-alamein"] {
            assert_eq!(forts(id), (4, 0), "{id}");
        }
        let (bardia, tobruk) = forts("crusader");
        assert_eq!((bardia, tobruk), (3, 4));
        for id in ["graziani", "desert-fox", "campaign", "campaign-rommel"] {
            assert_eq!(forts(id), (0, 0), "{id}");
        }
    }
}
