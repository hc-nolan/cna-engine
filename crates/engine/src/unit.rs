//! Units (counters), their types, and supply status.

use crate::map::Hex;
use crate::side::{Nationality, Side};
use serde::{Deserialize, Serialize};

pub type UnitId = u16;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum UnitType {
    Armor,
    Motorized,
    Infantry,
    Artillery,
    Air,
}

impl UnitType {
    pub fn is_mobile(self) -> bool {
        matches!(self, UnitType::Armor | UnitType::Motorized)
    }
    /// Movement allowance in CP per turn (research §6; tanks ~25, infantry ~10).
    pub fn movement_allowance(self) -> u8 {
        match self {
            UnitType::Armor => 25,
            UnitType::Motorized => 20,
            UnitType::Infantry => 10,
            UnitType::Artillery => 20,
            UnitType::Air => 12,
        }
    }
}

/// The Cohesion Level at which a unit stops functioning (§6.26).
pub const DISORGANIZED: i16 = -26;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SupplyStatus {
    InSupply,
    OutOfSupply,
}

/// Why a unit went short in a supply phase.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SupplyShortageReason {
    /// The side's standing supply order did not list the unit.
    NoOrder,
    /// A reachable depot did not have enough stock for the unit's draw.
    NoStock,
    /// Vehicle tanks could not be filled: no reachable fuel, or not enough
    /// truck points to haul it.
    NoFuel,
    /// A depot was in range only by truck, and no assigned truck point was left.
    NoTrucks,
    /// No owned depot could reach the unit within the haul budget or road net.
    OutOfReach,
}

impl SupplyShortageReason {
    pub fn key(self) -> &'static str {
        match self {
            SupplyShortageReason::NoOrder => "noOrder",
            SupplyShortageReason::NoStock => "noStock",
            SupplyShortageReason::NoFuel => "noFuel",
            SupplyShortageReason::NoTrucks => "noTrucks",
            SupplyShortageReason::OutOfReach => "outOfReach",
        }
    }
}

impl std::fmt::Display for SupplyShortageReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SupplyShortageReason::NoOrder => "no order",
            SupplyShortageReason::NoStock => "no stock",
            SupplyShortageReason::NoFuel => "no fuel",
            SupplyShortageReason::NoTrucks => "no trucks",
            SupplyShortageReason::OutOfReach => "out of reach",
        })
    }
}

/// Organizational size of a unit, largest to smallest (§9.2, §15.53).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Organization {
    Division,
    SuperBrigade,
    Brigade,
    Battalion,
    Company,
}

impl Organization {
    /// Stacking points (§9.4): division 5, super brigade 3, standard brigade 2,
    /// battalion 1, company 0.
    pub fn rank(self) -> u8 {
        match self {
            Organization::Division => 5,
            Organization::SuperBrigade => 3,
            Organization::Brigade => 2,
            Organization::Battalion => 1,
            Organization::Company => 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    pub nationality: Nationality,
    pub kind: UnitType,
    /// Current TOE strength points.
    pub strength: u8,
    pub max_strength: u8,
    /// Movement points remaining this turn.
    pub movement: u8,
    pub movement_allowance: u8,
    /// CP spent beyond the allowance this Operations Stage (§6.21).
    #[serde(default)]
    pub overrun: u16,
    /// Cohesion Level (§6.2): below zero is Disorganization, above it
    /// Reorganization.
    #[serde(default)]
    pub cohesion: i16,
    /// CP already spent defending in this Combat Segment (§11.24).
    #[serde(default)]
    pub defence_cp: u8,
    /// CP already spent attacking in this Combat Segment (§11.22).
    #[serde(default)]
    pub attack_cp: u8,
    /// An Italian battalion that got no pasta water this Game-Turn (§52.6).
    #[serde(default)]
    pub unfed: bool,
    /// Fuel carried by mobile/air units.
    pub fuel: u32,
    pub fuel_capacity: u32,
    /// §49.13 Fuel Points per 5 CP at full strength, sum(TOE × weapon rate).
    #[serde(default)]
    pub fuel_rate: u16,
    pub supply: SupplyStatus,
    /// Air units: sorties remaining this turn.
    pub missions: u8,
    pub missions_allowance: u8,
    /// Ammunition Points carried. A unit carries enough to fire once (§50.17).
    pub ammo: u16,
    /// What firing once takes now (§50.14).
    pub ammo_capacity: u16,
    /// Ammunition to fire the whole counter once at full strength.
    #[serde(default)]
    pub ammo_rate: u16,
    /// TOE points of infantry type: the only ones lost to lack of stores or
    /// water (§51.22, §52.53).
    #[serde(default)]
    pub infantry_toe: u8,
    /// Infantry battalions and companies (§52.41, §52.6).
    #[serde(default)]
    pub battalions: u8,
    /// HQ and engineer TOE points, which use one Stores Point each (§51.13).
    #[serde(default)]
    pub hq_toe: u8,
    /// Water Points carried.
    pub water: u32,
    /// Without water this Operations Stage (§52.5).
    #[serde(default)]
    pub dry: bool,
    /// Consecutive Operations Stages without water.
    #[serde(default)]
    pub dry_stages: u8,
    /// Consecutive Game-Turns without stores.
    #[serde(default)]
    pub weeks_without_stores: u8,
    /// `None` once eliminated (or not yet deployed).
    pub hex: Option<Hex>,
    /// Has attacked in the current Combat Segment.
    pub has_attacked: bool,
    /// Has been Close Assaulted in the current Combat Segment (§15.23).
    #[serde(default)]
    pub assaulted: bool,
    /// Ended a Movement Segment more than two hexes from the enemy, so may not
    /// move again in this Movement and Combat Phase (§8.23).
    #[serde(default)]
    pub halted: bool,
    /// Entered an enemy zone of control in this Movement Segment (§10.23).
    #[serde(default)]
    pub zoc_stopped: bool,
    /// Close Assaulted since the Phasing side last moved (§10.31).
    #[serde(default)]
    pub close_assaulted: bool,
    /// Raw Barrage Points that have hit it since then (§10.34).
    #[serde(default)]
    pub barraged: u16,
    /// Raw Barrage Points at full strength, sum(TOE × Barrage).
    #[serde(default)]
    pub raw_barrage: u16,
    /// Non-gun battalion-equivalents in the counter at full strength (§10.34).
    #[serde(default)]
    pub line_battalions: u8,
    /// Organizational size (§15.53).
    pub organization: Organization,
    /// Adjusted morale, −3..=+3 (§15.6).
    pub morale: i8,
    /// Engaged (§15.81): must pay to break off before moving (§8.66). Cleared
    /// at the end of the Operations Stage.
    pub contact: bool,
    /// Published anti-aircraft (flak) points at full strength.
    pub aa: u8,
    /// Raw close-assault points at full strength, attacking (§4.46).
    pub raw_off: u16,
    /// Raw close-assault points at full strength, defending (§4.46).
    pub raw_def: u16,
}

/// Placeholder AA used only when the OB roster has no usable row for a counter.
pub(crate) fn placeholder_aa(kind: UnitType) -> u8 {
    match kind {
        UnitType::Artillery => 2,
        _ => 0,
    }
}

/// Placeholder close-assault ratings per TOE point (§4.46): tank 3/3, infantry
/// 1/2, artillery 1/1.
pub(crate) fn placeholder_assault(kind: UnitType) -> (u8, u8) {
    match kind {
        UnitType::Armor => (3, 3),
        UnitType::Motorized | UnitType::Infantry => (1, 2),
        UnitType::Artillery => (1, 1),
        UnitType::Air => (0, 0),
    }
}

impl Unit {
    /// Construct a unit with the old type-default ratings. Kept for synthetic
    /// test states; scenario counters come through [`Unit::rated`] with their
    /// published order-of-battle ratings.
    pub fn new(
        id: UnitId,
        name: &str,
        side: Side,
        nationality: Nationality,
        kind: UnitType,
        strength: u8,
        organization: Organization,
        morale: i8,
        hex: Hex,
    ) -> Self {
        let (off, def) = placeholder_assault(kind);
        Unit::rated(
            id,
            name,
            side,
            nationality,
            kind,
            strength,
            organization,
            morale,
            placeholder_aa(kind),
            u16::from(strength) * u16::from(off),
            u16::from(strength) * u16::from(def),
            hex,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rated(
        id: UnitId,
        name: &str,
        side: Side,
        nationality: Nationality,
        kind: UnitType,
        strength: u8,
        organization: Organization,
        morale: i8,
        aa: u8,
        raw_off: u16,
        raw_def: u16,
        hex: Hex,
    ) -> Self {
        let air = kind == UnitType::Air;
        // §50.2: a barrage uses 4 per TOE point, infantry 1 (errata), others 2.
        let ammo_per_toe = match kind {
            UnitType::Artillery => 4,
            UnitType::Infantry | UnitType::Motorized => 1,
            _ => 2,
        };
        let ammo_rate = if air { 0 } else { u16::from(strength) * ammo_per_toe };
        // Without a roster row, an infantry counter is all infantry in one
        // battalion.
        let infantry = matches!(kind, UnitType::Infantry | UnitType::Motorized);
        let mut unit = Unit {
            id,
            name: name.to_string(),
            side,
            nationality,
            kind,
            strength,
            max_strength: if kind == UnitType::Air {
                nationality.squadron_capacity().1
            } else {
                strength
            },
            movement: kind.movement_allowance(),
            movement_allowance: kind.movement_allowance(),
            overrun: 0,
            cohesion: 0,
            defence_cp: 0,
            attack_cp: 0,
            unfed: false,
            fuel: 0,
            fuel_capacity: 0,
            // One rate point per TOE until the order of battle says otherwise.
            fuel_rate: u16::from(strength),
            supply: SupplyStatus::InSupply,
            missions: 2,
            missions_allowance: 2,
            ammo: ammo_rate,
            ammo_capacity: ammo_rate,
            ammo_rate,
            infantry_toe: if infantry { strength } else { 0 },
            battalions: u8::from(infantry),
            hq_toe: 0,
            water: 0,
            dry: false,
            dry_stages: 0,
            weeks_without_stores: 0,
            hex: Some(hex),
            has_attacked: false,
            assaulted: false,
            halted: false,
            zoc_stopped: false,
            close_assaulted: false,
            barraged: 0,
            raw_barrage: 0,
            line_battalions: 0,
            organization,
            morale,
            contact: false,
            aa,
            raw_off,
            raw_def,
        };
        unit.refill_tanks();
        unit.fill_water();
        unit
    }

    fn scaled(value: u32, strength: u8, max_strength: u8) -> u32 {
        if value == 0 || strength == 0 || max_strength == 0 {
            0
        } else {
            (value * u32::from(strength) + u32::from(max_strength) / 2)
                / u32::from(max_strength)
        }
    }

    /// Effective raw close-assault attack strength at the current TOE (§4.46).
    pub fn current_raw_off(&self) -> u32 {
        Self::scaled(u32::from(self.raw_off), self.strength, self.max_strength)
    }

    /// Effective raw close-assault defence strength at the current TOE (§4.46).
    /// Fuel Points this counter burns per 5 CP at its surviving strength.
    pub fn burn_rate(&self) -> u32 {
        match self.kind {
            UnitType::Air => 1,
            _ => Self::scaled(u32::from(self.fuel_rate), self.strength, self.max_strength),
        }
    }

    /// §49.13: fuel burned by a move of `cp`, per five CP or fraction.
    pub fn fuel_for(&self, cp: u32) -> u32 {
        self.burn_rate() * cp.div_ceil(5)
    }

    /// §49.14: CPA / 5 × consumption rate. Fuel over the new capacity is lost
    /// with the vehicles that carried it.
    pub fn sync_fuel(&mut self) {
        self.fuel_capacity = match self.kind {
            UnitType::Air => 8,
            kind if kind.is_mobile() => self.fuel_for(u32::from(self.movement_allowance)),
            _ => 0,
        };
        self.fuel = self.fuel.min(self.fuel_capacity);
        self.ammo_capacity = self.ammo_need();
        self.ammo = self.ammo.min(self.ammo_capacity);
    }

    pub fn refill_tanks(&mut self) {
        self.sync_fuel();
        self.fuel = self.fuel_capacity;
    }

    /// Install the order-of-battle rate on a freshly deployed counter.
    pub fn with_fuel_rate(mut self, rate: u16) -> Self {
        if rate > 0 {
            self.fuel_rate = rate;
        }
        self.refill_tanks();
        self
    }

    pub fn current_raw_def(&self) -> u32 {
        Self::scaled(u32::from(self.raw_def), self.strength, self.max_strength)
    }

    /// Effective flak points at the current TOE (§46: TOE × AA rating).
    pub fn current_aa(&self) -> u32 {
        Self::scaled(u32::from(self.aa), self.strength, self.max_strength)
    }

    /// Raw Barrage Points at the current TOE.
    pub fn current_raw_barrage(&self) -> u32 {
        Self::scaled(u32::from(self.raw_barrage), self.strength, self.max_strength)
    }

    /// Non-gun battalion-equivalents still in the counter (§10.34).
    pub fn non_gun_battalions(&self) -> u32 {
        self.surviving(self.line_battalions)
    }

    /// Set the counter's barrage strength and non-gun battalions.
    pub fn with_barrage(mut self, raw_barrage: u16, line_battalions: u8) -> Self {
        self.raw_barrage = raw_barrage;
        self.line_battalions = line_battalions;
        self
    }

    /// The Cohesion Level that binds now: an Italian battalion at -10 or worse
    /// without its pasta water is as if at -26 until it gets it (§52.6).
    pub fn effective_cohesion(&self) -> i16 {
        if self.unfed && self.cohesion <= -10 {
            self.cohesion.min(DISORGANIZED)
        } else {
            self.cohesion
        }
    }

    /// §6.26: it may not move, attack or defend.
    pub fn disorganized(&self) -> bool {
        self.effective_cohesion() <= DISORGANIZED
    }

    /// Spend CP, earning one Disorganization Point for each over the
    /// allowance, at once (§6.21, §6.22).
    pub fn spend_cp(&mut self, cp: u32) {
        let left = u32::from(self.movement);
        let over = cp.saturating_sub(left).min(u32::from(u16::MAX)) as u16;
        self.movement = left.saturating_sub(cp) as u8;
        self.overrun = self.overrun.saturating_add(over);
        self.cohesion = self.cohesion.saturating_sub_unsigned(over);
    }

    /// The most CP the unit may still spend of its own accord, or `None` for no
    /// limit. A CPA of ten or less stops at half as much again (§8.17); dry
    /// infantry and unfed Italians stop at the CPA (§52.52, §52.6).
    pub fn voluntary_cp(&self) -> Option<u32> {
        let left = u32::from(self.movement);
        if self.unfed || (self.dry && self.kind == UnitType::Infantry) {
            Some(left)
        } else if self.movement_allowance <= 10 {
            let extra = u16::from(self.movement_allowance / 2).saturating_sub(self.overrun);
            Some(left + u32::from(extra))
        } else {
            None
        }
    }

    /// Whether the unit may choose to spend `total` CP, the last `step` of them
    /// on one action. It may not begin an action once it has reached -26,
    /// though a single action may carry it past (§6.26).
    pub fn may_spend(&self, total: u32, step: u32) -> bool {
        let room = i32::from(self.movement) + i32::from(self.effective_cohesion())
            - i32::from(DISORGANIZED);
        !self.disorganized()
            && self.voluntary_cp().is_none_or(|most| total <= most)
            && ((total - step) as i32) < room
    }

    pub fn eliminated(&self) -> bool {
        self.hex.is_none()
    }

    fn surviving(&self, full: u8) -> u32 {
        Self::scaled(u32::from(full), self.strength, self.max_strength)
    }

    /// Stores for one Game-Turn: four per TOE point, one for HQ and engineer
    /// points (§51.11, §51.13).
    pub fn stores_draw(&self) -> u32 {
        if self.kind == UnitType::Air {
            return 0;
        }
        let hq = self.surviving(self.hq_toe).min(u32::from(self.strength));
        (u32::from(self.strength) - hq) * 4 + hq
    }

    /// Infantry TOE points still in the counter.
    pub fn infantry_points(&self) -> u8 {
        self.surviving(self.infantry_toe).min(u32::from(self.strength)) as u8
    }

    /// Water for one Operations Stage: one per infantry battalion, and one per
    /// other TOE point if the unit uses any CPA (§52.41, §52.42).
    pub fn stage_water(&self, moving: bool) -> u32 {
        if self.kind == UnitType::Air {
            return 0;
        }
        let battalions = if self.infantry_points() > 0 {
            self.surviving(self.battalions).max(u32::from(self.battalions.min(1)))
        } else {
            0
        };
        let vehicles = u32::from(self.strength - self.infantry_points());
        battalions + if moving { vehicles } else { 0 }
    }

    /// The Italian battalions' extra point when stores are handed out (§52.6).
    pub fn pasta_water(&self) -> u32 {
        if self.nationality.needs_pasta_water() && self.infantry_points() > 0 {
            self.surviving(self.battalions)
        } else {
            0
        }
    }

    /// Set the order-of-battle make-up of a counter.
    pub fn with_make_up(mut self, ammo_rate: u16, infantry_toe: u8, battalions: u8, hq_toe: u8) -> Self {
        if ammo_rate > 0 {
            // The order of battle rates a close assault. Artillery carries
            // enough to barrage, which uses twice that (§50.2).
            self.ammo_rate = match self.kind {
                UnitType::Artillery => ammo_rate.saturating_mul(2),
                _ => ammo_rate,
            };
            self.infantry_toe = infantry_toe;
            self.battalions = battalions;
            self.hq_toe = hq_toe;
            self.ammo_capacity = self.ammo_need();
            self.ammo = self.ammo_capacity;
            self.fill_water();
        }
        self
    }

    /// A week's water, carried on deployment.
    fn fill_water(&mut self) {
        self.water = self.stage_water(true) * 3 + self.pasta_water();
    }

    /// Ammunition to defend against one assault: artillery uses the gun-class
    /// close-assault rate, half its barrage load (§50.2).
    pub fn defence_ammo(&self) -> u16 {
        match self.kind {
            UnitType::Artillery => self.ammo_need().div_ceil(2),
            _ => self.ammo_need(),
        }
    }

    /// Ammunition to fire once at the surviving strength.
    pub fn ammo_need(&self) -> u16 {
        Self::scaled(u32::from(self.ammo_rate), self.strength, self.max_strength) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_scale_with_surviving_toe() {
        let mut unit = Unit::rated(
            1,
            "test",
            Side::Allied,
            Nationality::British,
            UnitType::Infantry,
            10,
            Organization::Brigade,
            0,
            12,
            125,
            143,
            Hex::new(0, 0),
        );
        assert_eq!(unit.current_aa(), 12);
        assert_eq!(unit.current_raw_off(), 125);
        assert_eq!(unit.current_raw_def(), 143);
        unit.strength = 5;
        assert_eq!(unit.current_aa(), 6);
        assert_eq!(unit.current_raw_off(), 63);
        assert_eq!(unit.current_raw_def(), 72);
        unit.strength = 0;
        assert_eq!(unit.current_aa(), 0);
        assert_eq!(unit.current_raw_off(), 0);
    }
}
