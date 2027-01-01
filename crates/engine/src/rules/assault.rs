//! Close Assault: a hex attacked and defended by every unit in it (§15), and
//! the losses each player allocates (§15.83).

use super::combat::{
    actual_strength, combat_result, org_shift, ratio_shift, Retreat, RetreatCause, ATTACK_CP,
};
use super::*;
use crate::state::Phase;
use std::collections::{BTreeMap, VecDeque};

/// CP a Phasing unit expends on a Probe (§11.23).
pub(super) const PROBE_CP: u8 = 2;
/// The Cohesion Level at which an assaulted unit surrenders (§15.88).
const SURRENDERS_AT: i16 = -17;
/// Raw Points are fractions of a unit's total; comparisons allow for rounding.
const EPSILON: f64 = 1e-6;

/// A unit that can absorb part of a loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Absorber {
    pub unit: UnitId,
    /// TOE Strength Points it can give up.
    pub toe: u8,
    /// Raw Close Assault Points those TOE Strength Points are worth.
    pub raw: u32,
}

/// Losses a player must share among the units of one hex (§15.83).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LossRequest {
    pub side: Side,
    pub hex: Hex,
    /// Raw Points the chosen TOE must at least absorb, with none to spare.
    pub points: u32,
    pub units: Vec<Absorber>,
}

impl LossRequest {
    fn per_toe(unit: &Absorber) -> f64 {
        f64::from(unit.raw) / f64::from(unit.toe.max(1))
    }

    fn total(&self) -> u32 {
        self.units.iter().map(|u| u.raw).sum()
    }

    /// The Raw Points to absorb: no more than the units are worth.
    fn owed(&self) -> f64 {
        f64::from(self.points.min(self.total()))
    }

    fn check(&self, losses: &[ToeLoss]) -> Result<(), String> {
        let mut absorbed = 0.0;
        let mut seen = Vec::new();
        for loss in losses {
            let Some(unit) = self.units.iter().find(|u| u.unit == loss.unit) else {
                return Err(format!("unit {} cannot absorb these losses", loss.unit));
            };
            if seen.contains(&loss.unit) {
                return Err(format!("unit {} is listed twice", loss.unit));
            }
            seen.push(loss.unit);
            if loss.toe > unit.toe {
                return Err(format!("unit {} has only {} TOE to lose", loss.unit, unit.toe));
            }
            absorbed += f64::from(loss.toe) * Self::per_toe(unit);
        }
        if absorbed + EPSILON < self.owed() {
            return Err(format!(
                "these losses absorb {absorbed:.1} Raw Points of the {} owed",
                self.owed()
            ));
        }
        for loss in losses.iter().filter(|l| l.toe > 0) {
            let unit = self.units.iter().find(|u| u.unit == loss.unit).unwrap();
            if absorbed - Self::per_toe(unit) + EPSILON >= self.owed() {
                return Err(format!(
                    "more TOE than owed: unit {} can keep a point",
                    loss.unit
                ));
            }
        }
        Ok(())
    }

    /// A valid allocation in proportion to each unit's strength, for a player
    /// who gives none.
    pub fn proportional(&self) -> Vec<ToeLoss> {
        let owed = self.owed();
        let total = f64::from(self.total().max(1));
        let share = |u: &Absorber| owed * f64::from(u.raw) / total;
        let mut toe: Vec<u8> = self
            .units
            .iter()
            .map(|u| match Self::per_toe(u) {
                per if per > 0.0 => (share(u) / per + EPSILON).floor() as u8,
                _ => 0,
            })
            .collect();
        let absorbed = |toe: &[u8]| -> f64 {
            self.units.iter().zip(toe).map(|(u, &t)| f64::from(t) * Self::per_toe(u)).sum()
        };
        while absorbed(&toe) + EPSILON < owed {
            let short = |i: usize| {
                share(&self.units[i]) - f64::from(toe[i]) * Self::per_toe(&self.units[i])
            };
            let Some(next) = (0..self.units.len())
                .filter(|&i| toe[i] < self.units[i].toe && self.units[i].raw > 0)
                .max_by(|&a, &b| short(a).total_cmp(&short(b)))
            else {
                break;
            };
            toe[next] += 1;
        }
        // Take back whatever the rounding no longer needs.
        for i in 0..toe.len() {
            while toe[i] > 0 && absorbed(&toe) - Self::per_toe(&self.units[i]) + EPSILON >= owed {
                toe[i] -= 1;
            }
        }
        self.units
            .iter()
            .zip(toe)
            .filter(|&(_, toe)| toe > 0)
            .map(|(u, toe)| ToeLoss { unit: u.unit, toe })
            .collect()
    }

    /// The allocation if the rules leave no choice.
    fn forced(&self) -> Option<Vec<ToeLoss>> {
        let able = self.units.iter().filter(|u| u.raw > 0).count();
        (able <= 1 || self.points >= self.total() || self.points == 0).then(|| self.proportional())
    }
}

/// The assaults a player announced, part way through resolution.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Battle {
    /// The attacking side.
    side: Side,
    /// Still to be rolled, each with whether it is a Probe.
    queue: VecDeque<(Assault, bool)>,
    current: Option<Rolled>,
    /// Units an earlier assault of this battle left Engaged.
    engaged: Vec<UnitId>,
}

/// One assault rolled and not yet applied.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Rolled {
    hex: Hex,
    probe: bool,
    attackers: Vec<(UnitId, u8)>,
    defenders: Vec<(UnitId, u8)>,
    requests: VecDeque<LossRequest>,
    attacker_losses: Vec<ToeLoss>,
    defender_losses: Vec<ToeLoss>,
    retreats: Vec<(UnitId, Vec<Hex>, u32, u8)>,
    engaged: bool,
    odds: (u32, u32),
    shift: i32,
    tags: String,
}

/// `value` of a whole unit, for `toe` of its `strength` TOE points.
fn share(value: u32, toe: u8, strength: u8) -> u32 {
    if strength == 0 {
        0
    } else {
        (value * u32::from(toe) + u32::from(strength) / 2) / u32::from(strength)
    }
}

/// §50.14: ammunition for `toe` of the unit's TOE.
pub(super) fn ammo_for(unit: &Unit, toe: u8) -> u16 {
    (u32::from(unit.ammo_capacity) * u32::from(toe)).div_ceil(u32::from(unit.strength.max(1))) as u16
}

/// §15.4: the Actual Points tanks lose for want of infantry. `hexes` maps each
/// hex to its tank TOE, infantry TOE and tank Raw Points.
fn combined_arms_penalty(hexes: &BTreeMap<(i16, i16), (u32, u32, u32)>) -> u32 {
    let unsupported: u32 = hexes.values().map(|&(tanks, foot, _)| tanks.saturating_sub(foot)).sum();
    let tank_raw: u32 = hexes.values().map(|&(.., raw)| raw).sum();
    unsupported.div_ceil(3).min(4).min((tank_raw + 5) / 10)
}

fn count_arms(
    hexes: &mut BTreeMap<(i16, i16), (u32, u32, u32)>,
    hex: Hex,
    kind: UnitType,
    toe: u8,
    raw: u32,
) {
    let entry = hexes.entry((hex.r, hex.q)).or_default();
    match kind {
        UnitType::Armor => {
            entry.0 += u32::from(toe);
            entry.2 += raw;
        }
        UnitType::Infantry | UnitType::Motorized => entry.1 += u32::from(toe),
        _ => {}
    }
}

/// §15.52, §15.63: the largest organization present, and its units' morale.
fn largest(units: &[&Unit]) -> (Organization, i32) {
    let top = units
        .iter()
        .map(|u| u.organization)
        .max_by_key(|o| o.rank())
        .unwrap_or(Organization::Company);
    let morale: Vec<i32> = units
        .iter()
        .filter(|u| u.organization == top)
        .map(|u| i32::from(u.morale))
        .collect();
    let mean = morale.iter().sum::<i32>() as f32 / morale.len().max(1) as f32;
    (top, mean.round() as i32)
}

/// Every TOE point each unit commits across the assaults, with `None` filled in.
fn committed(units: &std::collections::HashMap<UnitId, Unit>, assaults: &[Assault]) -> Result<Vec<Vec<(UnitId, u8)>>, ActionError> {
    let invalid = |message: String| ActionError::new(ActionErrorKind::InvalidTarget, message);
    let mut named: BTreeMap<UnitId, u32> = BTreeMap::new();
    for c in assaults.iter().flat_map(|a| &a.attackers) {
        *named.entry(c.unit).or_default() += c.toe.map_or(0, u32::from);
    }
    let mut left: BTreeMap<UnitId, u8> = BTreeMap::new();
    for (&id, &toe) in &named {
        let unit = units
            .get(&id)
            .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown attacker"))?;
        let rest = u32::from(unit.strength)
            .checked_sub(toe)
            .ok_or_else(|| invalid(format!("unit {id} has only {} TOE to commit", unit.strength)))?;
        left.insert(id, rest as u8);
    }
    assaults
        .iter()
        .map(|assault| {
            let mut out: Vec<(UnitId, u8)> = Vec::new();
            for c in &assault.attackers {
                if out.iter().any(|&(id, _)| id == c.unit) {
                    return Err(invalid(format!("unit {} is listed twice", c.unit)));
                }
                let toe = match c.toe {
                    Some(toe) => toe,
                    None => std::mem::take(left.get_mut(&c.unit).unwrap()),
                };
                if toe == 0 {
                    return Err(invalid(format!("unit {} commits no TOE", c.unit)));
                }
                out.push((c.unit, toe));
            }
            Ok(out)
        })
        .collect()
}

/// The TOE each unit commits over all the assaults.
fn toe_totals(shares: &[Vec<(UnitId, u8)>]) -> BTreeMap<UnitId, u8> {
    let mut total: BTreeMap<UnitId, u8> = BTreeMap::new();
    for &(id, toe) in shares.iter().flatten() {
        let sum = total.entry(id).or_default();
        *sum = sum.saturating_add(toe);
    }
    total
}

/// §15.25, §15.91: an assault is a Probe if the units making it commit less
/// than half their TOE, counting what they commit elsewhere.
fn probes(units: &std::collections::HashMap<UnitId, Unit>, shares: &[Vec<(UnitId, u8)>]) -> Vec<bool> {
    let mut total: BTreeMap<UnitId, u32> = BTreeMap::new();
    for &(id, toe) in shares.iter().flatten() {
        *total.entry(id).or_default() += u32::from(toe);
    }
    shares
        .iter()
        .map(|assault| {
            let used: u32 = assault.iter().map(|(id, _)| total[id]).sum();
            let have: u32 = assault.iter().map(|(id, _)| u32::from(units[id].strength)).sum();
            used * 2 < have
        })
        .collect()
}

impl GameState {
    /// The choice of losses the game is waiting on.
    pub fn loss_request(&self) -> Option<&LossRequest> {
        self.battle.as_ref()?.current.as_ref()?.requests.front()
    }

    /// Who the next action must come from.
    pub fn to_act(&self) -> Side {
        self.loss_request().map_or(self.active, |r| r.side)
    }

    /// The units a Close Assault on `hex` by `side` would be against.
    pub(super) fn defenders_at(&self, hex: Hex, side: Side) -> Vec<&Unit> {
        let mut units: Vec<&Unit> = self
            .units
            .values()
            .filter(|u| u.side != side && u.hex == Some(hex))
            .collect();
        units.sort_unstable_by_key(|u| u.id);
        // Squadrons stand in only when nothing else does (CNA-89).
        if units.iter().any(|u| u.kind != UnitType::Air) {
            units.retain(|u| u.kind != UnitType::Air);
        }
        units
    }

    pub(super) fn validate_assaults(&self, side: Side, assaults: &[Assault]) -> Result<(), ActionError> {
        let invalid = |message: String| ActionError::new(ActionErrorKind::InvalidTarget, message);
        if assaults.is_empty() || assaults.iter().any(|a| a.attackers.is_empty()) {
            return Err(invalid("an assault needs a hex and attackers".into()));
        }
        for (i, assault) in assaults.iter().enumerate() {
            // §15.23: one assault on a hex, with everyone in it.
            if assaults[..i].iter().any(|a| a.hex == assault.hex) {
                return Err(invalid("a hex may be assaulted only once: list all its attackers together".into()));
            }
            if self.defenders_at(assault.hex, side).is_empty() {
                return Err(invalid("no enemy unit on that hex".into()));
            }
            for c in &assault.attackers {
                if self.units.get(&c.unit).is_some_and(|u| u.kind == UnitType::Artillery) {
                    return Err(invalid(format!(
                        "unit {} is artillery: barrage with `attack` instead",
                        c.unit
                    )));
                }
            }
        }
        let shares = committed(&self.units, assaults)?;
        let probe = probes(&self.units, &shares);
        for ((assault, share), &probe) in assaults.iter().zip(&shares).zip(&probe) {
            let target = self.defenders_at(assault.hex, side)[0].id;
            for &(id, toe) in share {
                let ammo = ammo_for(&self.units[&id], toe);
                let cp = if probe { PROBE_CP } else { ATTACK_CP };
                let repeat = assaults.iter().any(|a| self.assaulted.contains(&a.hex))
                    || assaults
                        .iter()
                        .flat_map(|a| &a.attackers)
                        .any(|c| self.units.get(&c.unit).is_some_and(|u| u.has_attacked));
                let paid = if repeat { 0 } else { self.cp_already_paid(&self.units[&id], None) };
                self.validate_combatant(side, id, target, &assault.air_support, ammo, cp, paid)?;
            }
        }
        // Units sharing a hex share its dump.
        let mut from_dump: BTreeMap<(i16, i16), (u32, u32)> = BTreeMap::new();
        for (id, toe) in toe_totals(&shares) {
            let unit = &self.units[&id];
            let short = u32::from(ammo_for(unit, toe).saturating_sub(unit.ammo));
            if short > 0 {
                let at = unit.hex.unwrap();
                let held = self.ammo_in_hex(unit).map_or(0, |(_, held)| held);
                let drawn = from_dump.entry((at.r, at.q)).or_insert((0, held));
                drawn.0 += short;
                if drawn.0 > drawn.1 {
                    return Err(ActionError::new(
                        ActionErrorKind::OutOfAmmo,
                        format!("unit {id} lacks the ammunition for that many TOE points"),
                    ));
                }
            }
        }
        // A squadron flies only the sorties it has.
        let mut sorties: BTreeMap<UnitId, u8> = BTreeMap::new();
        for &id in assaults.iter().flat_map(|a| &a.air_support) {
            let listed = sorties.entry(id).or_default();
            *listed = listed.saturating_add(1);
            if *listed > self.units[&id].missions {
                return Err(ActionError::new(
                    ActionErrorKind::NoMissions,
                    format!("air unit {id} has only {} sorties", self.units[&id].missions),
                ));
            }
        }
        // §15.24: a unit assaulting several hexes needs them adjacent.
        for (i, a) in assaults.iter().enumerate() {
            for (j, b) in assaults.iter().enumerate().skip(i + 1) {
                let both = shares[i].iter().any(|(id, _)| shares[j].iter().any(|(o, _)| o == id));
                if both && a.hex.distance(b.hex) != 1 {
                    return Err(ActionError::new(
                        ActionErrorKind::NotAdjacent,
                        "a unit may split only between hexes adjacent to each other",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn resolve_assaults(&mut self, assaults: Vec<Assault>) {
        let side = self.units[&assaults[0].attackers[0].unit].side;
        // §8.22: the first attack after movement ends the Movement Segment. A
        // unit attacks once, and a hex is assaulted once, in a Combat Segment,
        // so a repeat is the next segment's combat (§8.25).
        let repeat = assaults.iter().any(|a| {
            a.attackers.iter().any(|c| self.units[&c.unit].has_attacked)
                || self.assaulted.contains(&a.hex)
        });
        if self.phase != Phase::Combat || repeat {
            self.open_combat_segment();
        }
        let shares = committed(&self.units, &assaults).expect("validated");
        let probe = probes(&self.units, &shares);
        // §50.14: ammunition for every point committed, rounded once a unit.
        for (id, toe) in toe_totals(&shares) {
            let need = ammo_for(&self.units[&id], toe);
            self.fire(id, need);
        }
        let queue = assaults
            .into_iter()
            .zip(shares)
            .zip(probe)
            .map(|((mut assault, shares), probe)| {
                assault.attackers = shares
                    .into_iter()
                    .map(|(unit, toe)| Commitment { unit, toe: Some(toe) })
                    .collect();
                (assault, probe)
            })
            .collect();
        self.battle = Some(Box::new(Battle { side, queue, current: None, engaged: Vec::new() }));
        self.advance_battle();
    }

    /// Roll and apply assaults until a player has a choice to make.
    fn advance_battle(&mut self) {
        while let Some(mut battle) = self.battle.take() {
            if let Some(rolled) = battle.current.as_mut() {
                while let Some(request) = rolled.requests.front() {
                    let Some(losses) = request.forced() else {
                        break;
                    };
                    if request.side == battle.side {
                        rolled.attacker_losses.extend(losses);
                    } else {
                        rolled.defender_losses.extend(losses);
                    }
                    rolled.requests.pop_front();
                }
                if !rolled.requests.is_empty() {
                    self.battle = Some(battle);
                    return;
                }
                let rolled = battle.current.take().unwrap();
                self.apply_assault(rolled, &mut battle.engaged);
            }
            let Some((assault, probe)) = battle.queue.pop_front() else {
                return;
            };
            battle.current = self.roll_assault(battle.side, assault, probe);
            self.battle = Some(battle);
        }
    }

    pub(super) fn validate_allocation(&self, side: Side, losses: &[ToeLoss]) -> Result<(), ActionError> {
        let request = self.loss_request().filter(|r| r.side == side).ok_or_else(|| {
            ActionError::new(ActionErrorKind::InvalidTarget, "you have no losses to allocate")
        })?;
        request
            .check(losses)
            .map_err(|message| ActionError::new(ActionErrorKind::InvalidAssignment, message))
    }

    pub(super) fn resolve_allocation(&mut self, losses: &[ToeLoss]) {
        let battle = self.battle.as_mut().expect("validated");
        let attacking = battle.side;
        let rolled = battle.current.as_mut().expect("validated");
        let request = rolled.requests.pop_front().expect("validated");
        let list = if request.side == attacking {
            &mut rolled.attacker_losses
        } else {
            &mut rolled.defender_losses
        };
        list.extend(losses.iter().filter(|l| l.toe > 0));
        self.advance_battle();
    }

    /// Commit both sides, roll the dice and plan the retreats. Nothing is lost
    /// until both players have allocated.
    fn roll_assault(&mut self, side: Side, assault: Assault, probe: bool) -> Option<Rolled> {
        let hex = assault.hex;
        // An earlier assault may have destroyed an attacker or emptied the hex.
        let attackers: Vec<(UnitId, u8)> = assault
            .attackers
            .iter()
            .filter_map(|c| {
                let unit = &self.units[&c.unit];
                let toe = c.toe.unwrap_or(unit.strength).min(unit.strength);
                (toe > 0 && !unit.eliminated()).then_some((c.unit, toe))
            })
            .collect();
        let present: Vec<UnitId> = self.defenders_at(hex, side).iter().map(|u| u.id).collect();
        if attackers.is_empty() || present.is_empty() {
            return None;
        }

        // §6.22, §11.25: CP are spent before the combat is resolved.
        let mut from: BTreeMap<(i16, i16), Hex> = BTreeMap::new();
        for &(id, _) in &attackers {
            let unit = self.units.get_mut(&id).unwrap();
            unit.has_attacked = true;
            let at = unit.hex.unwrap();
            from.insert((at.r, at.q), at);
        }
        for &at in from.values() {
            self.hex_pays_to_attack(at, side, if probe { PROBE_CP } else { ATTACK_CP });
        }
        self.assaulted.push(hex);
        self.close_assaulted.push(hex);

        // §15.88: at -17 or worse a unit surrenders. §15.15, §50.12: units out
        // of ammunition add nothing, and a hex with none surrenders.
        let mut able = Vec::new();
        for &id in &present {
            if self.units[&id].effective_cohesion() <= SURRENDERS_AT {
                self.eliminate_unit(id, "surrendered disorganized");
            } else {
                let need = self.units[&id].defence_ammo();
                if self.fire(id, need) {
                    able.push(id);
                }
            }
        }
        if able.is_empty() {
            let left: Vec<UnitId> = present.iter().copied().filter(|id| !self.units[id].eliminated()).collect();
            for id in left {
                self.eliminate_unit(id, "surrendered without ammunition");
            }
        }
        let defenders: Vec<(UnitId, u8)> = present
            .iter()
            .filter(|id| !self.units[id].eliminated())
            .map(|&id| (id, self.units[&id].strength))
            .collect();
        if defenders.is_empty() {
            self.vacated.push(hex);
            for &(id, _) in &attackers {
                self.reorganize(id);
                self.units.get_mut(&id).unwrap().contact = false;
            }
            return None;
        }

        // Raw strength is the published total scaled by the TOE in play (§4.46);
        // actual strength is raw/10 rounded (§11.3).
        let mut attack_arms = BTreeMap::new();
        let mut defence_arms = BTreeMap::new();
        let attack_raw: Vec<Absorber> = attackers
            .iter()
            .map(|&(id, toe)| {
                let u = &self.units[&id];
                let raw = share(u.current_raw_off(), toe, u.strength);
                count_arms(&mut attack_arms, u.hex.unwrap(), u.kind, toe, raw);
                Absorber { unit: id, toe, raw }
            })
            .collect();
        let defence_raw: Vec<Absorber> = defenders
            .iter()
            .map(|&(id, toe)| {
                let u = &self.units[&id];
                // §52.5: waterless defenders fight at half strength.
                let raw = if u.dry { u.current_raw_def() / 2 } else { u.current_raw_def() };
                if able.contains(&id) {
                    count_arms(&mut defence_arms, hex, u.kind, toe, raw);
                }
                Absorber { unit: id, toe, raw }
            })
            .collect();
        let a_raw: u32 = attack_raw.iter().map(|a| a.raw).sum();
        let d_raw: u32 = defence_raw.iter().filter(|a| able.contains(&a.unit)).map(|a| a.raw).sum();
        let (a_str, d_str) = actual_strength(a_raw, d_raw);
        let a_str = a_str.saturating_sub(combined_arms_penalty(&attack_arms));
        let d_str = d_str.saturating_sub(combined_arms_penalty(&defence_arms));

        let units = |ids: &[(UnitId, u8)]| -> Vec<&Unit> { ids.iter().map(|(id, _)| &self.units[id]).collect() };
        let (a_org, a_morale) = largest(&units(&attackers));
        let (d_org, d_morale) = largest(&units(&defenders));
        let terrain = self.terrain_shift(hex);
        let air = self.fly_support(&assault.air_support);
        let shift = air - terrain + org_shift(a_org, d_org) + ratio_shift(a_raw, d_raw) + a_morale - d_morale;

        // §11.27, §15.96: the defender pays less when badly outmatched, and
        // nothing against a hopeless Probe.
        let outmatched = a_str as i32 - d_str as i32 + shift <= -4;
        let cost = match (outmatched, probe) {
            (true, true) => 0,
            (true, false) => 1,
            _ => 3,
        };
        let everyone: Vec<UnitId> = self.ground_units_at(hex).iter().map(|u| u.id).collect();
        for id in everyone {
            if self.units[&id].side != side {
                self.pay_to_defend(id, cost);
            }
        }

        let result = combat_result(&mut self.rng, a_str, d_str, shift);

        // §15.82: each unit retreats as far as it can, round those gone before
        // it. The owner may choose to stand instead (CNA-119).
        let enemy = self.units[&attack_raw.iter().max_by_key(|a| a.raw).unwrap().unit].hex.unwrap();
        let all: Vec<Hex> = from.values().copied().collect();
        let mut order: Vec<UnitId> = defenders.iter().map(|&(id, _)| id).collect();
        order.sort_by_key(|id| (std::cmp::Reverse(self.units[id].stacking_points()), *id));
        let mut retreats = Vec::new();
        for id in order {
            let Retreat { path, cp, short } =
                self.plan_retreat_from(id, enemy, &all, result.defender_retreat_hexes, RetreatCause::Combat);
            if let Some(&to) = path.last() {
                self.units.get_mut(&id).unwrap().hex = Some(to);
            }
            retreats.push((id, path, cp, short));
        }
        for &(id, ..) in &retreats {
            self.units.get_mut(&id).unwrap().hex = Some(hex);
        }

        // §15.83: the attacker rounds up, shared between hexes in proportion;
        // the defender rounds down, adding 10% for each hex not retreated.
        let attacker_points = (a_raw * u32::from(result.attacker_loss_pct)).div_ceil(100);
        let defender_points = defence_raw
            .iter()
            .map(|a| {
                let short = retreats.iter().find(|r| r.0 == a.unit).map_or(0, |r| r.3);
                a.raw * u32::from(result.defender_loss_pct + 10 * short)
            })
            .sum::<u32>()
            / 100;
        let mut requests = VecDeque::new();
        // A side whose units rate nothing loses TOE by percentage instead of
        // being immune.
        let mut attacker_losses = Vec::new();
        let mut defender_losses = Vec::new();
        let by_percent = |absorbers: &[Absorber], pct: u8, up: bool| -> Vec<ToeLoss> {
            absorbers
                .iter()
                .map(|a| ToeLoss { unit: a.unit, toe: super::combat::toe_losses(a.toe, pct, up) })
                .filter(|l| l.toe > 0)
                .collect()
        };
        let d_total: u32 = defence_raw.iter().map(|a| a.raw).sum();
        if d_total == 0 {
            let short = retreats.iter().map(|r| r.3).max().unwrap_or(0);
            defender_losses = by_percent(&defence_raw, result.defender_loss_pct + 10 * short, false);
        } else if defender_points > 0 {
            requests.push_back(LossRequest {
                side: side.other(),
                hex,
                points: defender_points,
                units: defence_raw,
            });
        }
        if a_raw == 0 {
            attacker_losses = by_percent(&attack_raw, result.attacker_loss_pct, true);
        } else if attacker_points > 0 {
            let mut parts: Vec<(Hex, Vec<Absorber>, u32, u32)> = from
                .values()
                .map(|&at| {
                    let units: Vec<Absorber> = attack_raw
                        .iter()
                        .filter(|a| self.units[&a.unit].hex == Some(at))
                        .copied()
                        .collect();
                    let scaled = attacker_points * units.iter().map(|a| a.raw).sum::<u32>();
                    (at, units, scaled / a_raw, scaled % a_raw)
                })
                .collect();
            let mut spare = attacker_points - parts.iter().map(|p| p.2).sum::<u32>();
            let mut by_remainder: Vec<usize> = (0..parts.len()).collect();
            by_remainder.sort_by_key(|&i| std::cmp::Reverse(parts[i].3));
            for i in by_remainder {
                if spare == 0 {
                    break;
                }
                parts[i].2 += 1;
                spare -= 1;
            }
            for (at, units, points, _) in parts {
                if points > 0 {
                    requests.push_back(LossRequest { side, hex: at, points, units });
                }
            }
        }

        let mut tags = String::new();
        if probe {
            tags.push_str(" probe");
        }
        for (captured, tag) in [
            (result.attacker_captured, "attacker-captured"),
            (result.defender_captured, "defender-captured"),
        ] {
            if captured {
                let pct = crate::charts::prisoner_percent(self.rng.between(1, 6) as u8);
                tags.push_str(&format!(" {tag} {pct}%"));
            }
        }
        if let Some(short) = retreats.iter().map(|r| r.3).max().filter(|&s| s > 0) {
            tags.push_str(&format!(" stood {short}"));
        }

        Some(Rolled {
            hex,
            probe,
            attackers,
            defenders,
            requests,
            attacker_losses,
            defender_losses,
            retreats,
            // §15.93: a Probe engages nobody.
            engaged: result.engaged && !probe,
            odds: (a_str, d_str),
            shift,
            tags,
        })
    }

    /// Take the losses, march the retreats and record the assault.
    fn apply_assault(&mut self, rolled: Rolled, still_engaged: &mut Vec<UnitId>) {
        let total = |losses: &[ToeLoss]| losses.iter().map(|l| u32::from(l.toe)).sum::<u32>();
        let (a_lost, d_lost) = (total(&rolled.attacker_losses), total(&rolled.defender_losses));
        let losses: Vec<ToeLoss> = rolled
            .attacker_losses
            .iter()
            .chain(&rolled.defender_losses)
            .copied()
            .collect();
        for loss in &losses {
            self.apply_step_loss(loss.unit, loss.toe);
        }
        for (id, path, cp, short) in &rolled.retreats {
            if !self.units[id].eliminated() {
                let retreat = Retreat { path: path.clone(), cp: *cp, short: *short };
                self.retreat_unit(*id, &retreat);
            }
        }
        let held = rolled.defenders.iter().any(|(id, _)| self.units[id].hex == Some(rolled.hex));
        // §10.24: a hex the enemy has left may be advanced into.
        if !held {
            self.vacated.push(rolled.hex);
        }
        // §15.87: losing 30% of the TOE in one assault earns three DP.
        for (units, lost) in [(&rolled.attackers, a_lost), (&rolled.defenders, d_lost)] {
            let committed: u32 = units.iter().map(|&(_, toe)| u32::from(toe)).sum();
            if lost * 10 >= committed * 3 {
                for (id, _) in units {
                    self.units.get_mut(id).unwrap().cohesion -= 3;
                }
            }
        }
        // §15.81: both sides are locked until they break off or the stage ends;
        // a retreat overrides.
        let engaged = rolled.engaged && held;
        for &(id, _) in rolled.attackers.iter().chain(&rolled.defenders) {
            if engaged {
                still_engaged.push(id);
            }
            self.units.get_mut(&id).unwrap().contact = still_engaged.contains(&id);
        }
        if !held {
            for &(id, _) in &rolled.attackers {
                self.reorganize(id);
            }
        }
        let mut tags = rolled.tags.clone();
        if engaged {
            tags.push_str(" engaged");
        }
        let ids = |units: &[(UnitId, u8)]| units.iter().map(|&(id, _)| id).collect::<Vec<_>>();
        let (attackers, defenders) = (ids(&rolled.attackers), ids(&rolled.defenders));
        self.log.push(Event::Attack {
            turn: self.turn,
            attacker: attackers[0],
            defender: defenders[0],
            odds_numerator: rolled.odds.0,
            odds_denominator: rolled.odds.1,
            result: format!("diff {:+}{tags}", rolled.shift),
            attacker_losses: Some(a_lost.min(u32::from(u8::MAX)) as u8),
            defender_losses: Some(d_lost.min(u32::from(u8::MAX)) as u8),
            attackers,
            defenders,
            losses,
        });
    }
}
