//! The scenarios that carry the rulebook's own victory conditions: Graziani's
//! Offensive (§60), The Last Chance and The Long Retreat (§63), and the two
//! campaign games (§64).
//!
//! §64 prints no deployment. The full campaign opens on §60's and the shorter one
//! on §61's; what §64 adds is the schedule of formations arriving in and leaving
//! the theatre, folded here to the engine's counters. docs/data/setup-pages.md
//! records which printed entries were folded and which were left out.

use super::*;
use crate::campaign::{Automatic, CampaignRules, Ending, Level, Place, PlaceValue, Withdrawal};
use crate::victory::Grade;
use std::collections::HashSet;

type Printed = (char, i16, i16);

const TOBRUK: Printed = ('C', 48, 7);
const BARDIA: Printed = ('C', 43, 21);
const SOLLUM: Printed = ('C', 40, 21);
const HALFAYA: [Printed; 2] = [('C', 39, 22), ('C', 38, 21)];
const SIDI_BARRANI: Printed = ('C', 41, 31);
const SIDI_OMAR: Printed = ('C', 36, 18);
const MADDALENA: Printed = ('C', 30, 19);
const GIARABUB: Printed = ('C', 10, 14);
const SIWA: Printed = ('C', 1, 27);
const MATRUH: Printed = ('D', 37, 14);
const BENGHAZI: Printed = ('A', 48, 27);
const DERNA: Printed = ('B', 59, 25);
const JALO: Printed = ('B', 5, 13);
const EL_AGHEILA: Printed = ('A', 18, 16);
const MARBLE_ARCH: Printed = ('A', 21, 9);
const MERSA_BREGA: Printed = ('A', 20, 21);
/// One of §61.44's Axis dumps, where `desert_fox_base` puts it.
const AXIS_DUMP: Printed = ('A', 21, 10);
/// The nearest on-map port to the off-map Tripoli box (see `desert_fox_scenario`).
const TRIPOLI_BASE: Printed = ('A', 20, 10);
const ALEXANDRIA: [Printed; 2] = [('E', 36, 13), ('E', 37, 14)];
const CAIRO: [Printed; 5] = [
    ('E', 17, 30),
    ('E', 18, 29),
    ('E', 18, 30),
    ('E', 19, 30),
    ('E', 19, 31),
];

impl Theatre {
    /// The full transcribed map with the coast opened. Every scenario on this
    /// map starts here, before any unit is placed: a garrison settled on the
    /// closed map is pushed off its own port, and stays off it.
    pub(super) fn opened() -> Self {
        let mut theatre = Theatre::new();
        theatre.open_the_coast();
        theatre
    }

    fn hex(&self, (sheet, cc, rr): Printed) -> Hex {
        let (row, col) = self.at(sheet, cc, rr);
        Hex::from_offset(row, col)
    }

    fn place(&self, name: &str, printed: &[Printed]) -> Place {
        Place {
            name: name.to_string(),
            hexes: printed.iter().map(|&p| self.hex(p)).collect(),
        }
    }

    fn mark(&mut self, name: &str, (sheet, cc, rr): Printed) {
        self.objective(sheet, cc, rr, name);
    }

    /// Make the printed coast usable. The terrain transcription resolves the
    /// named towns and keeps them land, but used to make sea of them; this keeps
    /// them usable if a reread moves one, and carries the road across the swamp
    /// west of Alexandria that §8.37 opens only to the coast road the engine
    /// does not draw. Two dumps are opened as well, because a dump nobody can
    /// stand on can never be captured.
    fn open_the_coast(&mut self) {
        let ports = [
            TOBRUK,
            BARDIA,
            SOLLUM,
            SIDI_BARRANI,
            MATRUH,
            BENGHAZI,
            DERNA,
            EL_AGHEILA,
        ];
        let more = [MARBLE_ARCH, TRIPOLI_BASE, MERSA_BREGA, AXIS_DUMP];
        for printed in ports.into_iter().chain(more).chain(ALEXANDRIA).chain(CAIRO) {
            let hex = self.hex(printed);
            if self.map.get(hex).is_some_and(|c| !c.terrain.passable()) {
                self.lay(hex, Terrain::Clear);
            }
        }
        // The road west out of Alexandria.
        let (row, col) = self.hex(ALEXANDRIA[0]).to_offset();
        for step in 1..=3 {
            let hex = Hex::from_offset(row, col - step);
            if self
                .map
                .get(hex)
                .is_some_and(|c| c.terrain == Terrain::Swamp)
            {
                self.lay(hex, Terrain::Delta);
            }
        }
    }

    fn lay(&mut self, hex: Hex, terrain: Terrain) {
        let (row, col) = hex.to_offset();
        self.map.set_terrain(row, col, terrain);
    }

    /// Can a unit stand on this hex? Swamp never counts as dry ground, road or no.
    fn dry(&self, hex: Hex) -> bool {
        self.map.standable(hex)
    }

    /// Everywhere a unit could walk to from `start`.
    fn mainland(&self, start: Hex) -> HashSet<Hex> {
        let mut seen = HashSet::from([start]);
        let mut queue = vec![start];
        while let Some(hex) = queue.pop() {
            for next in hex.neighbors() {
                if self.dry(next) && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        seen
    }

    /// The Delta city hexes an army can actually reach. The transcription leaves
    /// some of them islands between sea and swamp, and a condition that needed
    /// one of those could never be met.
    fn reachable_cities(&self) -> Vec<(&'static str, Printed)> {
        let mainland = self.mainland(self.hex(MATRUH));
        ALEXANDRIA
            .iter()
            .map(|&p| ("Alexandria", p))
            .chain(CAIRO.iter().map(|&p| ("Cairo", p)))
            .filter(|&(_, p)| mainland.contains(&self.hex(p)))
            .collect()
    }

    /// Put one mark on each Delta city. Marking all seven hexes would make the
    /// Delta most of the objective list, under names that repeat; the conditions
    /// that turn on the other hexes name them in the victory text.
    fn mark_cities(&mut self) {
        let mut marked = "";
        for (name, printed) in self.reachable_cities() {
            if name != marked {
                self.mark(name, printed);
                marked = name;
            }
        }
    }

    /// Where Commonwealth arrivals land: the open ground nearest Alexandria that
    /// joins up with the desert. Open, because the town itself is at the end of a
    /// causeway one hex wide, where each arrival would shut in the one before.
    fn delta_entry(&self) -> Hex {
        let port = self.hex(ALEXANDRIA[0]);
        self.mainland(self.hex(MATRUH))
            .into_iter()
            .filter(|h| h.neighbors().iter().filter(|&&n| self.dry(n)).count() >= 4)
            .min_by_key(|h| (h.distance(port), h.to_offset()))
            .expect("Mersa Matruh is on the map")
    }
}

/// One arrival from the §64 schedule.
struct Arrival {
    turn: u32,
    name: &'static str,
    nationality: Nationality,
    kind: UnitType,
    strength: u8,
    organization: Organization,
    morale: i8,
}

const fn arrival(
    turn: u32,
    name: &'static str,
    nationality: Nationality,
    kind: UnitType,
    strength: u8,
    organization: Organization,
    morale: i8,
) -> Arrival {
    Arrival {
        turn,
        name,
        nationality,
        kind,
        strength,
        organization,
        morale,
    }
}

use Nationality::{British as BR, Commonwealth as CW, German as GER, Italian as ITA};
use Organization::{Battalion as BN, Brigade as BDE, Company as COY, Division as DIV};
use UnitType::{Armor as ARM, Artillery as ART, Infantry as INF, Motorized as MOT};

/// Commonwealth arrivals by Game-Turn, GT1 to GT111.
const COMMONWEALTH_ARRIVALS: &[Arrival] = &[
    arrival(1, "Polish (Carpathian) Brigade", CW, INF, 4, BDE, 1),
    arrival(2, "7th Royal Tank Regt", BR, ARM, 3, BN, 1),
    arrival(4, "3rd Kings Own Hussars", BR, ARM, 3, BN, 1),
    arrival(6, "6th NZ Bde", CW, INF, 4, BDE, 1),
    arrival(8, "11th Czech Bn", CW, INF, 2, BN, 0),
    arrival(9, "19th Australian Bde", CW, INF, 4, BDE, 1),
    arrival(13, "20th Australian Bde", CW, INF, 4, BDE, 1),
    arrival(14, "18th Australian Bde", CW, INF, 4, BDE, 1),
    // The 2nd Armoured Division, by brigade because its brigades leave separately.
    arrival(15, "1st Armoured Bde", BR, ARM, 4, BDE, 1),
    arrival(15, "3rd Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(15, "2nd Support Group", BR, MOT, 4, BDE, 0),
    arrival(16, "64th Medium Arty", BR, ART, 3, BN, 1),
    arrival(20, "26th Australian Bde", CW, INF, 4, BDE, 1),
    arrival(20, "22nd Guards Bde", BR, INF, 4, BDE, 1),
    arrival(21, "24th Australian Bde", CW, INF, 4, BDE, 1),
    arrival(23, "3rd Indian Motor Bde", CW, MOT, 4, BDE, 0),
    arrival(28, "4th Indian Division", CW, INF, 4, DIV, 1),
    arrival(29, "4th Royal Tank Regt", BR, ARM, 3, BN, 1),
    arrival(30, "11th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(30, "7th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(31, "Royal Dragoons", BR, MOT, 2, BN, 1),
    arrival(31, "6th NZ Bde", CW, INF, 3, BDE, 1),
    arrival(31, "1st Armoured Bde (training)", BR, ARM, 2, BDE, 0),
    arrival(32, "5th South African Bde", CW, INF, 5, BDE, 0),
    arrival(35, "14th Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(35, "5th NZ Bde", CW, INF, 4, BDE, 1),
    arrival(35, "2nd NZ Division", CW, INF, 5, DIV, 1),
    arrival(36, "1st Army Tank Bde", BR, ARM, 5, BDE, 1),
    arrival(36, "2nd South African Bde", CW, INF, 5, BDE, 0),
    arrival(36, "150th Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(37, "1st South African Bde", CW, INF, 5, BDE, 0),
    arrival(38, "3rd South African Bde", CW, INF, 5, BDE, 0),
    arrival(38, "6th South African Bde", CW, INF, 5, BDE, 0),
    arrival(38, "9th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(40, "10th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(40, "29th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(44, "4th SA Armoured Car Regt", CW, MOT, 2, BN, 0),
    arrival(44, "Corps Medium Arty", BR, ART, 3, BDE, 1),
    arrival(44, "4th South African Bde", CW, INF, 5, BDE, 0),
    arrival(47, "3rd SA Armoured Car Regt", CW, MOT, 2, BN, 0),
    arrival(47, "6th SA Armoured Car Regt", CW, MOT, 2, BN, 0),
    arrival(47, "SAS", BR, MOT, 1, COY, 2),
    arrival(50, "16th Infantry Bde", BR, INF, 4, BDE, 1),
    arrival(51, "22nd Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(51, "23rd Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(51, "32nd Army Tank Bde", BR, ARM, 5, BDE, 1),
    arrival(54, "14th Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(55, "67th Medium Arty", BR, ART, 3, BN, 1),
    arrival(58, "2nd Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(58, "12th Lancers", BR, MOT, 2, BN, 1),
    arrival(58, "150th Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(59, "1st Support Group", BR, MOT, 4, BDE, 1),
    arrival(62, "1st Free French Bde", CW, INF, 4, BDE, 1),
    arrival(69, "69th Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(69, "151st Infantry Bde", BR, INF, 5, BDE, 1),
    arrival(69, "8th Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(73, "10th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(73, "161st Indian Motor Bde", CW, MOT, 5, BDE, 1),
    arrival(75, "2nd Free French Bde", CW, INF, 4, BDE, 1),
    arrival(75, "9th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(80, "9th Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(82, "25th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(82, "20th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(82, "21st Indian Bde", CW, INF, 5, BDE, 1),
    arrival(85, "2nd NZ Division", CW, INF, 7, DIV, 2),
    arrival(86, "18th Indian Bde", CW, INF, 5, BDE, 1),
    arrival(86, "9th Australian Division", CW, INF, 7, DIV, 1),
    arrival(87, "23rd Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(87, "2nd Derbyshire Yeomanry", BR, MOT, 2, BN, 1),
    arrival(88, "24th Armoured Bde", BR, ARM, 5, BDE, 1),
    arrival(90, "131st Infantry Bde", BR, INF, 5, BDE, 0),
    arrival(90, "44th Home Counties Division", BR, INF, 6, DIV, 0),
    arrival(92, "51st Highland Division", BR, INF, 7, DIV, 1),
    arrival(93, "1st Greek Bde", CW, INF, 4, BDE, 1),
    arrival(95, "1st FF Flying Column", CW, MOT, 1, COY, 1),
];

/// Axis arrivals by Game-Turn, GT1 to GT111.
const AXIS_ARRIVALS: &[Arrival] = &[
    arrival(9, "XXV Corps Arty", ITA, ART, 4, BDE, -1),
    arrival(10, "61st Sirte Division", ITA, INF, 4, DIV, -1),
    arrival(11, "10th Bersaglieri Regt", ITA, MOT, 3, BDE, 0),
    arrival(12, "60th Sabratha Division", ITA, INF, 5, DIV, -1),
    arrival(13, "V (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(17, "XXI (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(18, "132nd Ariete Division", ITA, ARM, 6, DIV, 0),
    arrival(21, "3rd Aufklarungs Bn", GER, MOT, 2, BN, 1),
    arrival(21, "102nd Trento Division", ITA, MOT, 6, DIV, -1),
    arrival(21, "200th Engineer Bn", GER, INF, 2, BN, 0),
    arrival(21, "27th Brescia Division", ITA, INF, 5, DIV, -1),
    arrival(22, "17th Pavia Division", ITA, INF, 5, DIV, -1),
    arrival(24, "5th Light Division", GER, MOT, 7, DIV, 1),
    arrival(24, "25th Bologna Division", ITA, INF, 5, DIV, -1),
    arrival(25, "55th Savona Division", ITA, INF, 5, DIV, -1),
    arrival(26, "2nd Arty Raggruppamento", ITA, ART, 4, BDE, -1),
    arrival(28, "33rd Aufklarungs Bn", GER, MOT, 2, BN, 1),
    arrival(32, "15th Panzer Division", GER, ARM, 8, DIV, 2),
    arrival(32, "155th Rifle Regt", GER, INF, 4, BDE, 1),
    arrival(37, "361st Afrika Regt", GER, INF, 4, BDE, 1),
    arrival(43, "580th Aufklarungs Bn", GER, MOT, 2, BN, 1),
    arrival(45, "RECAM", ITA, MOT, 2, BN, 0),
    arrival(49, "200th Rifle Regt", GER, INF, 3, BDE, 1),
    arrival(50, "101st Trieste Division", ITA, MOT, 6, DIV, -1),
    arrival(55, "III (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(55, "LII (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(62, "133rd Littorio Division", ITA, ARM, 6, DIV, -1),
    arrival(70, "8th Armoured Bersaglieri Bn", ITA, MOT, 2, BN, 0),
    arrival(71, "LI (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(85, "Brandenburg Coy", GER, MOT, 1, COY, 2),
    arrival(90, "IV (M) Tank Bn", ITA, ARM, 2, BN, 0),
    arrival(91, "Ramcke Bde", GER, INF, 4, BDE, 1),
    arrival(92, "16th Pistoia Division", ITA, INF, 5, DIV, -1),
    arrival(94, "164th Light Division", GER, INF, 7, DIV, 1),
    arrival(94, "185th Folgore Division", ITA, INF, 5, DIV, 0),
    arrival(97, "136th GGFF Division", ITA, INF, 5, DIV, -1),
    arrival(99, "57th Bersaglieri Bn", ITA, MOT, 2, BN, 0),
];

/// Commonwealth formations recalled to Greece, Syria and the Far East. A name
/// listed twice on one turn is the same formation under the names the §60 and
/// §61 deployments give it.
const COMMONWEALTH_WITHDRAWALS: &[(u32, &str)] = &[
    (15, "4th Indian Division"),
    (23, "1st Armoured Bde"),
    (25, "2nd NZ Division"),
    (25, "6th NZ Bde"),
    (27, "6th Australian Division"),
    (27, "19th Australian Bde"),
    (36, "4th Indian Division"),
    (36, "16th Infantry Bde"),
    (40, "14th Infantry Bde"),
    (44, "150th Infantry Bde"),
    (46, "18th Australian Bde"),
    (46, "9th Indian Bde"),
    (49, "24th Australian Bde"),
    (50, "10th Indian Bde"),
    (51, "3rd Armoured Bde"),
    (53, "26th Australian Bde"),
    (53, "Tobruk Fortress (26th Aus Bde)"),
    (54, "20th Australian Bde"),
    (63, "Polish (Carpathian) Brigade"),
    (63, "Polish Bde (Cairo)"),
    (70, "14th Infantry Bde"),
    (70, "23rd Infantry Bde"),
    (72, "2nd NZ Division"),
    (72, "5th NZ Bde"),
    (72, "6th NZ Bde"),
    (73, "16th Infantry Bde"),
    (75, "7th Indian Bde"),
    (88, "3rd Indian Motor Bde"),
    (93, "25th Indian Bde"),
    (97, "22nd Guards Bde"),
    (100, "9th Indian Bde"),
    (108, "9th Australian Division"),
];

/// The schedule for a game whose turn 1 is Game-Turn `first`. Anything due in the
/// opening week of a later start is already in that start's own deployment.
fn arrivals(theatre: &Theatre, first: u32, last: u32) -> Vec<(u32, UnitSpec)> {
    let port = theatre.delta_entry().to_offset();
    let (base_sheet, base_cc, base_rr) = TRIPOLI_BASE;
    let base = theatre.at(base_sheet, base_cc, base_rr);
    COMMONWEALTH_ARRIVALS
        .iter()
        .map(|a| (Side::Allied, port, a))
        .chain(AXIS_ARRIVALS.iter().map(|a| (Side::Axis, base, a)))
        .filter(|(_, _, a)| a.turn <= last && (first == 1 || a.turn > first))
        .map(|(side, (row, col), a)| {
            let spec = UnitSpec::new(
                a.name,
                side,
                a.nationality,
                a.kind,
                a.strength,
                a.organization,
                a.morale,
                row,
                col,
            );
            (a.turn - first + 1, spec)
        })
        .collect()
}

fn withdrawals(first: u32, last: u32) -> Vec<Withdrawal> {
    COMMONWEALTH_WITHDRAWALS
        .iter()
        .filter(|(turn, _)| *turn <= last && *turn > first)
        .map(|&(turn, name)| Withdrawal {
            turn: turn - first + 1,
            side: Side::Allied,
            name: name.to_string(),
        })
        .collect()
}

/// Name, side, nationality, kind, strength, organisation, morale, printed hex.
type Garrison = (
    &'static str,
    Side,
    Nationality,
    UnitType,
    u8,
    Organization,
    i8,
    Printed,
);

/// §60's deployment in full: the formations `compass_scenario` stands on, and the
/// smaller printed garrisons it leaves out. They matter here because Giarabub and
/// Fort Maddalena are named in the victory conditions.
fn september_1940() -> (Theatre, Vec<UnitSpec>, Vec<(Side, u32)>) {
    let (mut theatre, mut units) = compass_base(Theatre::opened());
    // Everything the Axis is sent lands at Tripoli, which is off this map.
    let (sheet, cc, rr) = TRIPOLI_BASE;
    theatre.published_port(sheet, cc, rr, Side::Axis, "Ras el Ali (Tripoli base)");
    // §60.34 prints a dump at C0716, which is what feeds Giarabub.
    theatre.port('C', 7, 16, Side::Axis, "Giarabub dump", 100);
    // The other half of the Libyan Tank Command, the desert posts, the Tripoli
    // garrison divisions, and the one British brigade printed in Cairo.
    let (al, ax) = (Side::Allied, Side::Axis);
    let extra: &[Garrison] = &[
        ("Aresca Tank Regt", ax, ITA, ARM, 3, BDE, -1, ('C', 39, 19)),
        ("Trivoli Tank Regt", ax, ITA, ARM, 3, BDE, -1, BARDIA),
        ("Giarabub Garrison", ax, ITA, INF, 2, BN, 0, GIARABUB),
        (
            "Fort Maddalena Garrison",
            ax,
            ITA,
            INF,
            2,
            BN,
            -1,
            MADDALENA,
        ),
        (
            "Bir Scheferzen Garrison",
            ax,
            ITA,
            INF,
            2,
            BN,
            -1,
            ('C', 34, 19),
        ),
        ("El Grein Garrison", ax, ITA, INF, 2, BN, -1, ('C', 17, 15)),
        ("Mechili Garrison", ax, ITA, INF, 2, BN, -1, ('B', 49, 21)),
        (
            "Libyan Parachute Regt",
            ax,
            ITA,
            INF,
            2,
            BN,
            0,
            ('B', 55, 4),
        ),
        ("2nd CCNN Division", ax, ITA, INF, 4, DIV, 0, TRIPOLI_BASE),
        ("3rd CCNN Division", ax, ITA, INF, 4, DIV, 0, TRIPOLI_BASE),
        ("16th Infantry Bde", al, BR, INF, 4, BDE, 1, ('E', 18, 29)),
    ];
    let mut taken: Vec<Hex> = units
        .iter()
        .map(|u| Hex::from_offset(u.row, u.col))
        .collect();
    for &(name, side, nationality, kind, strength, organization, morale, (sheet, cc, rr)) in extra {
        let (row, col) = theatre.at(sheet, cc, rr);
        let (row, col) = theatre.nearest_free(row, col, &taken);
        taken.push(Hex::from_offset(row, col));
        units.push(UnitSpec::new(
            name,
            side,
            nationality,
            kind,
            strength,
            organization,
            morale,
            row,
            col,
        ));
    }
    settle(&theatre, &mut units);
    // §60.31 and §60.41 first line, then §60.33 and §60.43 second and third line.
    let trucks = vec![(al, 177 + 195), (ax, 360 + 420)];
    (theatre, units, trucks)
}

/// §60 Graziani's Offensive: GT1 to GT6, September and October 1940, on the
/// ladder of conditions in §60.81.
pub fn graziani_scenario() -> Scenario {
    let (mut theatre, units, trucks) = september_1940();
    for (name, printed) in [
        ("Tobruk", TOBRUK),
        ("Bardia", BARDIA),
        ("Sollum", SOLLUM),
        ("Halfaya Pass", HALFAYA[0]),
        ("Sidi Omar", SIDI_OMAR),
        ("Fort Maddalena", MADDALENA),
        ("Giarabub", GIARABUB),
        ("Siwa", SIWA),
        ("Sidi Barrani", SIDI_BARRANI),
        ("Mersa Matruh", MATRUH),
    ] {
        theatre.mark(name, printed);
    }
    theatre.mark_cities();

    let delta: Vec<Printed> = ALEXANDRIA.iter().chain(&CAIRO).copied().collect();
    let sollum = || theatre.place("Sollum", &[SOLLUM]);
    let maddalena = || theatre.place("Fort Maddalena", &[MADDALENA]);
    let siwa = || theatre.place("Siwa", &[SIWA]);
    let halfaya = || theatre.place("Halfaya Pass", &HALFAYA);
    let level = |side, grade, all_of| Level {
        side,
        grade,
        all_of,
    };
    let levels = vec![
        level(
            Side::Axis,
            Grade::Strategic,
            vec![theatre.place("any hex of Alexandria or Cairo", &delta)],
        ),
        level(
            Side::Axis,
            Grade::Decisive,
            vec![theatre.place("Mersa Matruh", &[MATRUH]), siwa()],
        ),
        level(
            Side::Axis,
            Grade::Tactical,
            vec![
                theatre.place("Sidi Barrani", &[SIDI_BARRANI]),
                sollum(),
                maddalena(),
                theatre.place("Giarabub", &[GIARABUB]),
            ],
        ),
        level(
            Side::Allied,
            Grade::Strategic,
            vec![theatre.place("Tobruk", &[TOBRUK])],
        ),
        level(
            Side::Allied,
            Grade::Decisive,
            vec![
                sollum(),
                halfaya(),
                siwa(),
                theatre.place("Bardia", &[BARDIA]),
                maddalena(),
                theatre.place("Sidi Omar", &[SIDI_OMAR]),
            ],
        ),
        level(
            Side::Allied,
            Grade::Tactical,
            vec![sollum(), halfaya(), siwa()],
        ),
    ];
    let rules = CampaignRules {
        ending: Ending::Levels(levels),
        open_theatre: true,
        base: Some(theatre.hex(TRIPOLI_BASE)),
        turns_elapsed: 0,
        opening_initiative: Some((Side::Axis, 1)),
        ..CampaignRules::default()
    };
    Scenario {
        id: "graziani".to_string(),
        name: "Graziani's Offensive (§60)".to_string(),
        turn_horizon: 6,
        start_year: 1940,
        start_month: 9,
        reinforcements: arrivals(&theatre, 1, 6),
        map: theatre.map,
        units,
        trucks,
        rules,
    }
    .rated()
}

/// §64.73's table, and the marks that show it on the map.
fn campaign_rules(theatre: &mut Theatre, first: u32, last: u32) -> CampaignRules {
    // (place, hex, Axis points, Commonwealth points)
    let table = [
        ("Mersa Matruh", MATRUH, 100, 10),
        ("Sidi Barrani", SIDI_BARRANI, 50, 10),
        ("Siwa", SIWA, 20, 10),
        ("Jalo", JALO, 10, 20),
        ("Giarabub", GIARABUB, 15, 10),
        ("Bardia", BARDIA, 100, 50),
        ("Sollum", SOLLUM, 25, 10),
        ("Tobruk", TOBRUK, 200, 100),
        ("Derna", DERNA, 25, 50),
        ("Benghazi", BENGHAZI, 75, 100),
    ];
    let mut places = Vec::new();
    for (name, printed, axis, allied) in table {
        theatre.mark(name, printed);
        places.push(PlaceValue {
            place: theatre.place(name, &[printed]),
            axis,
            allied,
        });
    }
    theatre.mark_cities();
    let cities = theatre
        .reachable_cities()
        .into_iter()
        .map(|(_, printed)| theatre.hex(printed))
        .collect();
    CampaignRules {
        turns_elapsed: first - 1,
        // §64.4: the opening of whichever group the campaign starts from.
        opening_initiative: Some((Side::Axis, if first == 1 { 1 } else { 27 })),
        ending: Ending::Points {
            places,
            axis_only: false,
        },
        // §64.72 counts from GT35.
        automatic: Some(Automatic {
            cities,
            cut_off_from: 35 - first + 1,
        }),
        open_theatre: true,
        base: Some(theatre.hex(TRIPOLI_BASE)),
        withdrawals: withdrawals(first, last),
        ob_splits: Vec::new(),
    }
}

/// §64 The Campaign for North Africa: GT1 to GT111, September 1940 to the end of
/// 1942, from §60's deployment.
pub fn campaign_scenario() -> Scenario {
    let (mut theatre, units, trucks) = september_1940();
    let rules = campaign_rules(&mut theatre, 1, 111);
    Scenario {
        id: "campaign".to_string(),
        name: "The Campaign for North Africa (§64)".to_string(),
        turn_horizon: 111,
        start_year: 1940,
        start_month: 9,
        reinforcements: arrivals(&theatre, 1, 111),
        map: theatre.map,
        units,
        trucks,
        rules,
    }
    .rated()
}

/// §64's shorter campaign: from Rommel's arrival (GT26) to GT111, on §61's
/// deployment.
pub fn campaign_rommel_scenario() -> Scenario {
    let DesertFox {
        mut theatre,
        units,
        reinforcements: refitting,
        trucks,
    } = desert_fox_base(Theatre::opened());
    let rules = campaign_rules(&mut theatre, 26, 111);
    let (row, col) = theatre.delta_entry().to_offset();
    let mut reinforcements: Vec<(u32, UnitSpec)> = refitting
        .into_iter()
        .map(|(turn, spec)| (turn, UnitSpec { row, col, ..spec }))
        .collect();
    reinforcements.extend(arrivals(&theatre, 26, 111));
    Scenario {
        id: "campaign-rommel".to_string(),
        name: "The Campaign from Rommel's Arrival (§64)".to_string(),
        turn_horizon: 86,
        start_year: 1941,
        start_month: 3,
        map: theatre.map,
        units,
        reinforcements,
        trucks,
        rules,
    }
    .rated()
}

/// §63.91 The Last Chance: one week, GT102, to break through to Alexandria.
pub fn last_chance_scenario() -> Scenario {
    let (mut theatre, units, trucks) = alamein_base(Theatre::opened());
    theatre.mark("Alexandria", ALEXANDRIA[0]);
    let rules = CampaignRules {
        ending: Ending::Breakthrough {
            city: ALEXANDRIA.iter().map(|&p| theatre.hex(p)).collect(),
            origin: (theatre.min_row, theatre.min_col),
        },
        open_theatre: true,
        turns_elapsed: 101,
        opening_initiative: Some((Side::Axis, 102)),
        ..CampaignRules::default()
    };
    Scenario {
        id: "last-chance".to_string(),
        name: "The Last Chance (§63)".to_string(),
        turn_horizon: 1,
        start_year: 1942,
        start_month: 10,
        map: theatre.map,
        units,
        reinforcements: Vec::new(),
        trucks,
        rules,
    }
    .rated()
}

/// §63.92 The Long Retreat: GT102 to GT111. The Axis cannot win the battle, only
/// decide how much of Libya it still holds at the end.
pub fn long_retreat_scenario() -> Scenario {
    let (mut theatre, units, trucks) = alamein_base(Theatre::opened());
    // Somewhere to fall back on: without the Tripoli base nothing west of
    // Benghazi could be held in supply, and §63.92 scores two places there.
    let (sheet, cc, rr) = TRIPOLI_BASE;
    theatre.published_port(sheet, cc, rr, Side::Axis, "Ras el Ali (Tripoli base)");
    let mut places = Vec::new();
    for (name, printed, points) in [
        ("Mersa Matruh", MATRUH, 1),
        ("Bardia", BARDIA, 3),
        ("Tobruk", TOBRUK, 5),
        ("Derna", DERNA, 2),
        ("Benghazi", BENGHAZI, 3),
        ("El Agheila", EL_AGHEILA, 1),
        ("Marble Arch", MARBLE_ARCH, 1),
    ] {
        theatre.mark(name, printed);
        places.push(PlaceValue {
            place: theatre.place(name, &[printed]),
            axis: points,
            allied: 0,
        });
    }
    let rules = CampaignRules {
        ending: Ending::Points {
            places,
            axis_only: true,
        },
        open_theatre: true,
        base: Some(theatre.hex(TRIPOLI_BASE)),
        withdrawals: withdrawals(102, 111),
        turns_elapsed: 101,
        opening_initiative: Some((Side::Axis, 102)),
        ..CampaignRules::default()
    };
    Scenario {
        id: "long-retreat".to_string(),
        name: "The Long Retreat (§63)".to_string(),
        turn_horizon: 10,
        start_year: 1942,
        start_month: 10,
        map: theatre.map,
        units,
        reinforcements: Vec::new(),
        trucks,
        rules,
    }
    .rated()
}
