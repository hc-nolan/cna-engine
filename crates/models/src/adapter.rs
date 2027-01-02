//! The [`Agent`] trait and provider registry.

use crate::clock::TurnClock;
use crate::watch::Watcher;
use async_trait::async_trait;
use cna_engine::{Action, ActionError, Observation};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    Mock,
    OpenAi,
    OpenAiCompatible,
    Anthropic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    pub provider: Provider,
    pub name: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub temperature: f32,
    /// Cap the reply length, in tokens. A plan that overruns the cap cannot be
    /// parsed, so leave room for the whole array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Ask for JSON mode; off unless set. Some OpenAI-compatible gateways stall
    /// on `response_format: json_object`, and it only allows an object, so the
    /// plan is then asked for as `{"actions": [...]}` rather than an array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_mode: Option<bool>,
    /// How much thinking a reasoning model is allowed to do before answering.
    /// `minimal` (or `none`) turns a 500-token deliberation into a 20-token one:
    /// the plan is a small JSON array, and the model does not need to reason its
    /// way to it. Unset sends no field unless `CNA_REASONING_EFFORT` is set; a
    /// forced follow-up lowers a configured effort to `minimal`, except `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// Extra request headers, for gateways that route by session or vendor.
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub headers: std::collections::HashMap<String, String>,
}

impl AgentConfig {
    pub fn mock(name: &str) -> Self {
        AgentConfig {
            provider: Provider::Mock,
            name: name.to_string(),
            model: "mock".to_string(),
            base_url: None,
            api_key: None,
            temperature: 0.0,
            max_tokens: None,
            json_mode: None,
            reasoning_effort: None,
            headers: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("http error: {0}")]
    Http(String),
    #[error("api error: {0}")]
    Api(String),
    #[error("could not parse action JSON: {0}")]
    Parse(String),
    #[error("time limit reached: {0}")]
    Timeout(String),
}

impl ModelError {
    /// A reply we could not read is worth asking for again; an HTTP failure is not
    /// (the gateway already answered, badly).
    pub fn is_parse_error(&self) -> bool {
        matches!(self, ModelError::Parse(_))
    }
}

#[async_trait]
pub trait Agent: Send + Sync {
    fn name(&self) -> &str;

    /// Produce the next turn's plan — an ordered list of actions. `feedback`
    /// carries the previous plan's first validation error (if any) so the model
    /// can correct itself.
    async fn act(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
    ) -> Result<Vec<Action>, ModelError>;

    /// Produce the next turn's plan with optional recalled memory to condition
    /// on. The default drops the context and behaves exactly like [`Agent::act`],
    /// so an agent that knows nothing about memory keeps working.
    async fn act_with_context(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        _context: Option<&str>,
    ) -> Result<Vec<Action>, ModelError> {
        self.act(obs, feedback).await
    }

    /// Produce the next plan inside a turn's thinking budget. Model agents tell
    /// the model how much time is left and enforce the limit; a simple agent
    /// ignores the clock and keeps the old behaviour.
    async fn act_with_clock(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        context: Option<&str>,
        _clock: TurnClock,
    ) -> Result<Vec<Action>, ModelError> {
        self.act_with_context(obs, feedback, context).await
    }

    /// Free-form text generation — used for post-game strategy narratives.
    async fn chat(&self, system: &str, user: &str) -> Result<String, ModelError>;
}

pub fn build_agent(config: &AgentConfig) -> Box<dyn Agent> {
    build_watched_agent(config, None)
}

/// [`build_agent`], with someone watching: the model's plans are streamed and
/// each piece of reasoning and reply goes to `watcher` as it arrives.
pub fn build_watched_agent(config: &AgentConfig, watcher: Option<Watcher>) -> Box<dyn Agent> {
    match config.provider {
        Provider::Mock => Box::new(crate::mock::MockAgent::new(config.name.clone())),
        Provider::OpenAi | Provider::OpenAiCompatible => {
            Box::new(crate::openai::OpenAiAgent::new(config).watched(watcher))
        }
        Provider::Anthropic => Box::new(crate::anthropic::AnthropicAgent::new(config).watched(watcher)),
    }
}

/// The system prompt and JSON action schema shared by all LLM agents.
pub const ACTION_SCHEMA_DOC: &str = r#"You are the commander of one side in a digital adaptation of SPI's "The Campaign for North Africa": the Western Desert, 1940-42, weekly turns. The war is about the coast road and its ports. Supply comes from ports along the coast; whoever holds the ports can push, and whoever outruns them stalls in the desert.

HOW YOU PLAY
You receive a JSON observation. Your reply should include your whole plan for this week as a JSON ARRAY of actions, in order - move several units, attack, recon, then endTurn. Write whatever else you want to say alongside it; the engine reads the actions from the JSON array.

WHAT WINNING MEANS
The observation's `victory` says exactly how this game is judged; read it first. In most scenarios the side holding more named objectives at the final turn wins and a tie is a draw: there, holding an objective you already hold is worth nothing and taking one your opponent holds is worth two. Other scenarios score places by points, or name the places each side must hold, and then only a unit in supply standing on the place counts. Objectives change hands only when a unit stands on the hex, and they do not change back on their own. Check `objectives`: each carries a `name`, who `held_by`, and `distance` from your nearest unit. If you spend a week without moving toward an objective you hold fewer of, you are losing ground.

HOW A WEEK WORKS
One week is three Operations Stages; Initiative is rolled once a week (a die plus each side's rating for the date), and its holder chooses at the start of EVERY stage whether to move first or last. `initiative` names the holder. When `can_declare` is true you hold it and may choose: {"type":"declareInitiative","moveFirst":false} hands the enemy the first move of this stage, so you answer it; send that alone, and you are asked for your moves afterwards. If you just act or end the turn, you move first. Moving last in one stage and first in the next gives you two turns in a row. Supply, fuel evaporation and attrition are weekly. Movement and combat points reset each stage. Plan the week, not a single order.

YOUR SUPPLY ORDER (STANDING)
No order, no supply. Each side has one standing supply order: an ordered list of unit ids, highest priority first. Every supply phase feeds the listed units in that order from your depots and trucks; units left out go short (they are not resupplied). The order lasts until you replace it, so send it when your priority changes and when reinforcements arrive.
Send {"type":"supplyOrder","units":[3,1,4]} to replace it. A supplyOrder is outside the 3-to-8 action limit: include it alongside your moves and attacks when needed. In 5v5 team play only the CinC agent may send a supplyOrder; other roles' supply orders are refused as NotControlled.

YOUR TRUCK ASSIGNMENTS (STANDING)
Truck points are not spent automatically. Each supply phase has `trucks_weekly` points; a unit beyond foot haul from a depot (and not on the road/coast network) can only be fed by spending one truck point on it. Send {"type":"truckOrder","assignments":[{"unit":3,"points":1},{"route":{"q":2,"r":14},"points":2}]} to assign points to a formation (a unit id) or to a depot route (any unit drawing by truck from that depot). A truck-delivered unit uses its own formation assignment first, then a route assignment from the depot that feeds it. Feeding a formation takes one truck point, plus one for each 120 Fuel Points hauled to it. The order is standing until replaced; total assigned points cannot exceed `trucks_weekly`; points only cover the targets named, so an unassigned unit that needs a truck goes short with `noTrucks`. A truckOrder is outside the 3-to-8 action limit, and in 5v5 team play only the CinC may send it.
FORWARD SUPPLY DUMPS
A forward dump is a stocked depot you build in the field. Send {"type":"buildDump","unit":<unitId>} to build one on the hex of a ground unit you own; the hex must be ground with no existing depot or dump, and the dump starts empty with the terrain's published §54.5 stock capacity (village larger, major city unlimited, other terrain the standard dump). Send {"type":"stockDump","from":<hex>,"to":<hex>,"resource":"ammo"|"fuel"|"stores"|"water","points":<n>} to move points of one commodity from one of your depots into one of your forward dumps; the dump must be within your haul reach of the source depot and under its capacity. Unlike ports, forward dumps are not replenished each week; their stock stays until used or destroyed. If an enemy ground unit overruns a forward dump's hex, the dump and all its stock are lost. `supply.depots` shows each dump's `hex`, `stock`, `capacity` and `forward: true`; build and stock actions are outside the 3-to-8 action limit, and in 5v5 team play only the CinC may send a stockDump.
Check `supply` in the observation before you decide:
- `supply.orders` is your standing order, highest priority first.
- `supply.truck_assignments` lists your standing truck assignments (target and points); `supply.trucks_assigned` totals them.
- `supply.trucks_free` and `supply.trucks_weekly` are truck points left this week and your weekly allowance.
- `supply.depots` lists your depots with current `stock` and `capacity`, each split into `ammo`, `fuel`, `stores` and `water` points, and `forward: true` for your forward supply dumps. The four are separate stocks. Water exists only where there is a well (major cities and oases never run out; villages yield a die roll) or where it was carried to a dump. At a Commonwealth port `tonnage_left` is what can still be moved through it this week, shared by ammo (4 tons a point), fuel (1/8) and stores (1).
- `supply.convoy_mix` (Axis only) is your standing convoy order; if it is missing, nothing is sailing and your ports get nothing.
- `supply.shortages_this_week` reports units that already went short this week, why (`reason`: `noOrder`, `noStock`, `noTrucks`, `outOfReach`, or `noFuel` when the unit was fed but its tanks could not be filled), what they needed (`demand`), which commodities did not arrive (`missing`; a unit short only of ammo stays in supply but cannot attack), and what it cost (`strength_lost`).
- `supply.shortages_next_week` forecasts which units will go short in the next supply phase under your current orders and truck assignments; change them now if you do not like the forecast. The opening week deploys with full stocks; from the next supply phase, no order means no supply. Across a month change the Axis forecast assumes the median convoy die, so treat it as an estimate.

WHAT YOUR UNITS ARE
- Capability Points (`movement`) are your allowance for ONE Operations Stage, shared by both sides' turns in it, and come back in full at the next. Moving, attacking (5, or 2 for a probe), defending (3, or 1 when badly outmatched) and retreating all cost them, and combat charges every unit in the hex; terrain costs vary.
- You may spend past the allowance: each point over costs one point of `cohesion`. A unit with an allowance of 10 or less stops at half as much again by its own choice; dry infantry and Italians without pasta water may not go past it at all. Defending and retreating are charged even so.
- At cohesion -17 an assaulted unit surrenders. At -26 it cannot move, attack or defend, and surrenders when an enemy moves adjacent. An Italian battalion at -10 or worse without pasta water counts as -26 until fed. A stage with nothing spent wins back 5 (up to 0); losing 30% in one assault costs 3; driving a defender from its hex wins 3 (up to +10).
- Stores: every TOE point eats 4 a week (HQ and engineers 1). Infantry without stores for two weeks running lose 2% of their TOE, after four 4%, and so on; guns and tanks are not lost. An oasis feeds any unit on it.
- Ammo: a unit carries enough to fire its whole strength ONCE, attacking or defending, and is resupplied weekly or from your own dump or port in its hex. A unit with none cannot attack, and if assaulted it SURRENDERS and is destroyed; a barrage does not make it surrender. Artillery carries a barrage load and uses half of it to defend an assault.
- `fuel` is for vehicles only, in Fuel Points. A move burns the unit's fuel rate for every 5 movement points or part of 5 (more and thirstier vehicles burn more), and its tanks (`fuel_capacity`) hold exactly one full movement allowance. Tanks fill only from depot or dump fuel, in supply-order priority; hauling by truck costs one truck point per 120 Fuel Points. Fuel evaporates (6% a week, 9% for Commonwealth through August 1941), and a vehicle without enough fuel cannot move. Infantry marches on its feet.
- `water` is what the unit carries; it drinks every Operations Stage, one per infantry battalion plus one per gun or vehicle TOE point that moves or fights, unless it stands on a well. A dry unit cannot make a close assault and defends at half; dry vehicles cannot move; infantry dry for a second stage running lose a TOE point each stage. Italian battalions want one extra point a week for pasta.
- `missions` are air sorties.
- `organization` and `morale` shift the assault columns: close assault favours the bigger formation and the better morale, and a 2:1 raw-strength edge is +2 columns.
- STACKING: several of your units may share a hex, up to 6 stacking points (3 in mountains, 8 in a major city): division 5, super brigade 3, brigade 2, battalion 1, company 0. Friends may be moved through freely; the limit applies where a move ends. A motorized unit gets no road benefit entering a hex where it would make more than 5 points on the road.
- CLOSE ASSAULT is against a hex: every unit in it defends together and it can be assaulted once per Combat Segment, so put every attacker in one `assault`. A unit may split its TOE between adjacent enemy hexes. An assault whose units commit under half their TOE is a Probe: 2 CP, no engagement. Tanks need as many infantry TOE points attacking or defending from their own hex, or lose up to 4 points of strength.
- LOSSES: when a combat costs you strength that several units could bear, your observation carries `loss_request`: send one `allocateLosses` that absorbs at least its `points`, where each unit's TOE point is worth `raw`/`toe` points, with no TOE point more than needed. Orders after an assault that leads to this are dropped, and you are asked again once it is settled.
- ZONES: a stack's points and defence add up. A friendly unit in a hex cancels the enemy zone there for movement and retreat.
- Major cities are fortified: a defender in Benghazi, Tobruk, Bardia or Helwan shifts 3 columns against the attacker, in Cairo or Alexandria 4, and it ignores retreat results.
- `fortifications` lists constructed forts by hex and level: a defender there shifts level + 1 columns against the attacker, added to the terrain's own shift. Unlike a major city, a fort does not stop a retreat.
- A defender forced to retreat moves away from the attacker towards its nearest depot or major city, spending movement points and fuel. Each hex it cannot retreat (blocked by enemy units, stacking limits, enemy zones of control or terrain, or a vehicle with no fuel or water) costs it another 10% of its strength, so leave room behind a defender. Movement points spent retreating are gone for that Operations Stage, and those past the allowance cost cohesion.
- Assault can leave units `contact: true` (engaged). An engaged unit must spend 4 movement points breaking off before it can move; `moves` already includes that cost. The marker comes off at the end of the Operations Stage.
- ZONES OF CONTROL: a hex holding more than a battalion (more than 1 stacking point) with ammunition and at least 10 raw defensive points controls the six hexes around it. You must stop on entering an enemy zone, and cannot move again until after combat. A unit that starts in one pays 2 movement points to leave (4 if engaged) and may not step straight into another enemy zone, except into a hex the enemy left in the last combat. A unit with no ammunition may not enter one.
- COMBAT IN ENEMY ZONES IS COMPULSORY: `must_attack` lists each enemy `target` whose zone holds your `units` (artillery alone is excused). Attack each one with one of its `attackers` (one low on CP may only manage a probe) before you move again after combat, or end your turn; otherwise that order is refused. An artillery barrage holds a target off only if it is strong enough, and `attackers` includes artillery only when it is. If a target has no `attackers`, your units there retreat three hexes and lose cohesion, or surrender if they cannot. Attacking uses your ammunition, so go into contact only where you can fight.
- Each stage is repeated movement and combat segments, taken from the order of your actions: your moves are one Movement Segment, the attacks that follow are one Combat Segment, and a move after an attack starts the next. ORDER ALL LONG MARCHES BEFORE YOUR FIRST ATTACK: when combat begins, every unit of yours more than 2 hexes from all enemy ground units is halted for the rest of the stage. Units within 2 hexes may move and attack again.
- A unit may attack again, and an enemy may be attacked again, in a later segment (ordering a repeat starts one), as long as the unit has 5 points it may spend and ammunition. Combat is not free - a 1:1 assault on a dug-in defender is how a division disappears.

HOW TO ACTUALLY PLAY IT
- Mass before you attack. Surround a hex and assault it with everything in one action; a defender is only hit once per segment.
- Do not outrun supply: a unit far from a stocked port is a unit that cannot move next week.
- `units` are yours. `enemy` lists every enemy counter on the map: where it is, its name, type and size. Its strength and supplies are secret. Recon before you commit: air reconnaissance adds a `sighting` with a reported `strength`, which may be out by up to 2 either way, as of the week in `turn`.
- Every move should serve a goal - take an objective, close on an enemy, or shorten your supply line. A unit that shuffles between the same two hexes week after week is a unit you are wasting.

YOUR PLANS
Each of your units can carry a standing intent: `{"type":"plan","unit":N,"goal":<hex>,"note":"1st Armoured: Tobruk, then hold"}`. It costs nothing, it is never refused, and it is echoed back in `plans` every week - with the hex's name, how many hexes the unit still has to go, and the week you wrote it - until you replace it or the unit is destroyed.
This exists because a week is short and a campaign is long. Without a plan, each week starts from nothing and a unit re-decides its direction from scratch; that is how a unit spends eleven weeks walking between the same three hexes. With a plan, the week's job is "get three hexes closer", and `moves` is aimed at the plan: `toward` becomes your plan's hex and `gain` counts hexes closed on it.
Write plans at the start of a game and change them when the situation does - an objective taken, a supply line cut, a unit mauled. A plan you never revise is as bad as no plan.
- A unit that does not appear in `moves` cannot move this stage (dry, out of movement, halted, disorganized, or boxed in). Do not order it to move; nothing about the destination will make it legal.
- The observation carries `moves`: for each of your units, up to twelve destinations it can reach this stage, each with `to` (the hex it ends on), `cp` and `fuel` cost, `dp` (cohesion it will cost; 0 within the allowance), and `toward`/`gain` (the objective it closes on, and by how many hexes). Send `{"type":"move","unit":N,"to":<hex>}` and the engine plots the route; if the hex is taken by the time your order is applied, the unit stops as close to it as it can get this week. A hex that is not on the menu is usually sea, mountain or out of reach - that is what gets refused.

ACTION VARIANTS (hexes are {"q":int,"r":int} axial coordinates)
- {"type":"move","unit":<unitId>,"to":<hex>}   the destination decides; the engine finds the route.
- {"type":"plan","unit":<unitId>,"goal":<hex>,"note":"<one line>"}   write down what this unit is doing. Free, never refused for game reasons, and echoed in `plans` every week until you replace it.
- {"type":"supplyOrder","units":[<unitId>,...]}   replace your standing supply priority order (highest first). Units left out go short next week. Standing until changed; separate from the 3-to-8 action limit.
- {"type":"truckOrder","assignments":[{"unit":<unitId>,"points":<n>},{"route":<hex>,"points":<n>}]}   replace your standing truck point assignments to formations and depot routes. Total points cannot exceed your weekly pool; unassigned truck deliveries go short with `noTrucks`. Standing until changed; separate from the 3-to-8 action limit.
- {"type":"buildDump","unit":<unitId>}   build a forward supply dump on that ground unit's hex. Fails if the hex is not passable ground or already has a depot or dump.
- {"type":"convoyOrder","ammoPercent":<n>,"fuelPercent":<n>,"storesPercent":<n>}   Axis only: how to load your convoys, starting with next week's. Percentages of the tonnage, adding to 100. A ton makes 1/4 ammo point, 8 fuel points or 1 stores point. NOTHING SAILS until you send one; it then stands until changed. Water is never shipped: it comes from wells.
- {"type":"stockDump","from":<hex>,"to":<hex>,"resource":"ammo"|"fuel"|"stores"|"water","points":<n>}   move points of one commodity from one of your depots into one of your forward dumps. Fails if the source lacks stock, the target is not your forward dump, or the dump is out of reach or over capacity.
- {"type":"assault","assaults":[{"hex":<hex>,"attackers":[{"unit":<unitId>,"toe":<n>},...],"airSupport":[<airUnitId>,...]},...]}  close assault one or more enemy hexes with adjacent ground units. List every hex and attacker of this Combat Segment in one action; `toe` is optional (omit it to commit all).
- {"type":"attack","attacker":<unitId>,"target":<unitId>,"airSupport":[<airUnitId>,...]}  an artillery barrage on one unit 1-2 hexes away (the only way guns attack), or one unit assaulting the target's hex alone.
- {"type":"allocateLosses","losses":[{"unit":<unitId>,"toe":<n>},...]}   only when `loss_request` is present, and then send it alone.
- {"type":"airRecon","squadron":<airUnitId>,"target":<hex>}  reports the strength of enemy ground units in and around the hex.
- {"type":"bomb","squadron":<airUnitId>,"target":<hex>}  bombs a depot (disrupts supply) or pins enemies; enemy air within 15 hexes may scramble.
- {"type":"declareInitiative","moveFirst":<bool>}   only when `can_declare` is true: move first or last this stage.
- {"type":"pass"}
- {"type":"endTurn"}   end the week when you are finished.

Keep the plan to the actions that matter: 3 to 8, plus supply orders or dump actions when your logistics change. A longer plan is not a better one, and every action is checked against the rules.

READING THE OBSERVATION
- `theatre` is the map as glyphs, one character per cell: `~` sea, `.` open desert, `^` rough going, `#` mountain or city, `$` a port or depot, `*` an objective nobody holds, `O` an objective you hold, `@` one the enemy holds, `A` your units, `x` enemy units. This is the picture to reason from.
- `terrain` is the same map at full resolution if you need exact hexes: terrain row = r - terrainOrigin[0], column = q + (r - (r&1))/2 - terrainOrigin[1]. Codes: S sea, . clear, D desert, G rough, M mountain, L salt marsh, B rock, F vegetation, A delta, W swamp, E escarpment, R road, T track, C coast, O oasis, V village, K city.
- `role_views` partitions your units by staff role. In single-agent play you are the whole staff; in 5v5 play you command only your role's units, and only the CinC may set the supply order or truck order.

IMPORTANT: Your reply must contain the plan as a JSON array of actions so the engine can read it."#;

/// The prompt as a spectator sees it: the system instructions and the user
/// message of one call, labelled.
pub fn shown_prompt(system: &str, user: &str) -> String {
    format!("## System\n{}\n\n## User\n{}", system.trim(), user.trim())
}

pub fn build_user_prompt(
    obs_json: &str,
    feedback: Option<&ActionError>,
    context: Option<&str>,
) -> String {
    build_user_prompt_with_time(obs_json, feedback, context, None)
}

/// The user prompt with the turn's remaining thinking time, when there is one.
pub fn build_user_prompt_with_time(
    obs_json: &str,
    feedback: Option<&ActionError>,
    context: Option<&str>,
    time_left: Option<Duration>,
) -> String {
    let mut s = format!("Observation:\n{obs_json}");
    if let Some(context) = context.map(str::trim).filter(|c| !c.is_empty()) {
        s.push_str("\n\n## What you remember from your own past games\n");
        s.push_str(context);
    }
    if let Some(e) = feedback {
        s.push_str(&format!(
            "\n\nYour previous action was illegal: {e}. Correct it and resubmit a legal action."
        ));
    }
    if let Some(left) = time_left {
        let seconds = left.as_secs_f64().ceil() as u64;
        s.push_str(&format!(
            "\n\n## Time limit\nYou have {seconds} seconds left to complete this turn. Send your plan before the limit is reached; when it is up the current call is stopped and you get one short chance to send the plan, or the turn is skipped."
        ));
    }
    s
}

/// How long an HTTP request may take when there is no tighter turn limit.
pub(crate) fn http_timeout() -> Duration {
    Duration::from_secs(
        std::env::var("CNA_HTTP_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(180),
    )
}

/// How long the client may wait for DNS, TCP and TLS setup before a failed
/// connection attempt is refunded to the turn clock.
pub(crate) fn connect_timeout() -> Duration {
    Duration::from_secs(
        std::env::var("CNA_CONNECT_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(10),
    )
}

/// Run a future under what is left of the active turn clock. A buffered provider
/// reply or a stream that stops arriving is interrupted when the budget runs out.
pub(crate) async fn within_remaining<T, F>(
    clock: Option<&TurnClock>,
    future: F,
) -> Result<T, ModelError>
where
    F: std::future::Future<Output = Result<T, ModelError>>,
{
    let left = clock.and_then(TurnClock::remaining);
    match left {
        Some(left) if left.is_zero() => Err(ModelError::Timeout(
            "the model had no time left to answer".to_string(),
        )),
        Some(left) => match tokio::time::timeout(left, future).await {
            Ok(result) => result,
            Err(_) => Err(ModelError::Timeout(
                "the model was still answering".to_string(),
            )),
        },
        None => future.await,
    }
}

/// Parse a model's action JSON, tolerating wrappers (markdown fences, `<term>`
/// tags, surrounding prose, and XML `<parameter name="…">…</parameter>` output).
pub fn parse_action(content: &str) -> Result<Action, ModelError> {
    // 1. Direct JSON.
    if let Ok(action) = serde_json::from_str(content) {
        return Ok(action);
    }
    // 2. First `{...}` object embedded in noise.
    if let (Some(start), Some(end)) = (content.find('{'), content.rfind('}')) {
        if end > start {
            if let Ok(action) = serde_json::from_str(&content[start..=end]) {
                return Ok(action);
            }
        }
    }
    // 3. XML `<parameter name="key">value</parameter>` form.
    if let Some(v) = xml_parameters_to_json(content) {
        if let Ok(action) = serde_json::from_value(v) {
            return Ok(action);
        }
    }
    let snippet: String = content.chars().take(120).collect();
    Err(ModelError::Parse(format!("no valid JSON in: {snippet}…")))
}

/// Parse a model's turn plan — a JSON array of actions — tolerating a single
/// action object, markdown fences, surrounding prose, and the field spellings a
/// model reaches for when it has not read the schema closely (`action` instead of
/// `type`, `to` instead of a one-step `path`, `{"actions": [...]}`).
///
/// A refusal should mean the engine rejected a legal-looking order, not that the
/// harness could not read the envelope: those are different failures and only one
/// of them is worth measuring.
pub fn parse_plan(content: &str) -> Result<Vec<Action>, ModelError> {
    if let Some(actions) = plan_from_json(content.trim()) {
        return Ok(actions);
    }
    // Complete plan-shaped blocks embedded in prose. Arrays (and the actions
    // wrapper) win over a lone action object mentioned in a sentence, and the
    // last array wins so a draft example cannot replace the final plan. A
    // plan-shaped block that is broken or unclosed is an error, never a reason
    // to pick an action out of its middle.
    let mut lists: Vec<Vec<Action>> = Vec::new();
    let mut singles: Vec<Vec<Action>> = Vec::new();
    let bytes = content.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'[' | b'{') || !looks_like_plan_start(content, i) {
            i += 1;
            continue;
        }
        let Some(end) = json_block_end(content, i) else {
            let snippet: String = content[i..].chars().take(120).collect();
            return Err(ModelError::Parse(format!("plan block was never closed: {snippet}…")));
        };
        let block = &content[i..=end];
        match plan_candidate(block) {
            Some(PlanCandidate::List(actions)) => lists.push(actions),
            Some(PlanCandidate::One(actions)) => singles.push(actions),
            // A plan-shaped block that is not JSON at all (trailing comma, comment,
            // cut-off object) is an error. Valid JSON that holds no action is just
            // something quoted in the prose; keep looking for the plan.
            None if serde_json::from_str::<serde_json::Value>(block).is_err() => {
                let snippet: String = block.chars().take(120).collect();
                return Err(ModelError::Parse(format!("no valid action plan in: {snippet}…")));
            }
            None => {}
        }
        i = end + 1;
    }
    if let Some(actions) = lists.pop() {
        return Ok(actions);
    }
    if let Some(actions) = singles.pop() {
        return Ok(actions);
    }
    // XML `<parameter>` form → single action.
    if let Some(v) = xml_parameters_to_json(content) {
        if let Ok(action) = serde_json::from_value(v) {
            return Ok(vec![action]);
        }
    }
    let snippet: String = content.chars().take(120).collect();
    Err(ModelError::Parse(format!("no valid action plan in: {snippet}…")))
}

/// A plan shaped like an array or wrapper object, or a single action object.
enum PlanCandidate {
    List(Vec<Action>),
    One(Vec<Action>),
}

/// A plan held in a direct JSON array or object, including the alias
/// spellings and the `{"actions": [...]}` wrapper.
fn plan_from_json(text: &str) -> Option<Vec<Action>> {
    match plan_candidate(text)? {
        PlanCandidate::List(actions) | PlanCandidate::One(actions) => Some(actions),
    }
}

fn plan_candidate(text: &str) -> Option<PlanCandidate> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let list = match &value {
        serde_json::Value::Array(items) => !items.is_empty(),
        serde_json::Value::Object(map) => ["actions", "plan", "orders", "moves"]
            .iter()
            .any(|key| map.get(*key).is_some_and(|v| v.is_array())),
        _ => false,
    };
    let actions = actions_from_value(&value)?;
    Some(if list {
        PlanCandidate::List(actions)
    } else {
        PlanCandidate::One(actions)
    })
}

/// Whether a bracket starts something shaped like the plan, rather than prose
/// that happens to use brackets (`[the fast one]`, `{probably}`).
fn looks_like_plan_start(content: &str, start: usize) -> bool {
    let next = content[start + 1..].chars().find(|c| !c.is_whitespace());
    match content.as_bytes()[start] {
        b'[' => matches!(next, Some('{') | Some(']')),
        b'{' => matches!(next, Some('"')),
        _ => false,
    }
}

/// End of the balanced JSON block that starts at `start` (a `{` or `[`),
/// respecting strings and escapes. None while the block is unterminated.
fn json_block_end(content: &str, start: usize) -> Option<usize> {
    let mut closers: Vec<u8> = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    for (i, &b) in content.as_bytes().iter().enumerate().skip(start) {
        if quoted {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quoted = false;
            }
            continue;
        }
        match b {
            b'"' => quoted = true,
            b'[' => closers.push(b']'),
            b'{' => closers.push(b'}'),
            b']' | b'}' => {
                if closers.pop() != Some(b) {
                    return None;
                }
                if closers.is_empty() {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Read a plan out of a JSON value, rewriting the near-miss spellings a model
/// uses before deserialising. Returns None when nothing in the value is an
/// action, so the caller can keep trying the other shapes.
fn actions_from_value(value: &serde_json::Value) -> Option<Vec<Action>> {
    let list: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items.clone(),
        // `{"actions": [...]}`, `{"plan": [...]}`, `{"orders": [...]}`
        serde_json::Value::Object(map) => {
            let nested = ["actions", "plan", "orders", "moves"]
                .iter()
                .find_map(|k| map.get(*k).and_then(|v| v.as_array()).cloned());
            match nested {
                Some(items) => items.clone(),
                None => vec![value.clone()],
            }
        }
        _ => return None,
    };
    let actions: Vec<Action> = list
        .iter()
        .map(normalize_action)
        .filter_map(|v| serde_json::from_value::<Action>(v).ok())
        .collect();
    if actions.is_empty() {
        None
    } else {
        Some(actions)
    }
}

/// One action object, with `action`/`kind`/`name` accepted for `type`, a
/// one-step `to` accepted for `path`, and "q,r" strings accepted for hexes.
fn normalize_action(value: &serde_json::Value) -> serde_json::Value {
    let serde_json::Value::Object(map) = value else {
        return value.clone();
    };
    let mut out = map.clone();

    if !out.contains_key("type") {
        for key in ["action", "kind", "name", "command"] {
            if let Some(serde_json::Value::String(kind)) = map.get(key) {
                out.insert("type".to_string(), serde_json::Value::String(kind.clone()));
                break;
            }
        }
    }
    if let Some(serde_json::Value::String(kind)) = out.get("type") {
        if let Some(canonical) = canonical_kind(kind) {
            out.insert("type".to_string(), serde_json::Value::String(canonical));
        }
    }

    // `unit` may arrive as `unitId` / `unit_id` / `id`.
    if !out.contains_key("unit") {
        for key in ["unitId", "unit_id", "id"] {
            if let Some(v) = map.get(key) {
                out.insert("unit".to_string(), v.clone());
                break;
            }
        }
    }

    // A move may name only its destination.
    if !out.contains_key("path") {
        if let Some(destination) = map.get("to").or_else(|| map.get("target")).or_else(|| map.get("destination")) {
            out.insert("path".to_string(), serde_json::Value::Array(vec![hex_value(destination)]));
        }
    } else if let Some(serde_json::Value::Array(path)) = map.get("path") {
        let rewritten: Vec<serde_json::Value> = path.iter().map(hex_value).collect();
        out.insert("path".to_string(), serde_json::Value::Array(rewritten));
    }
    // An attack names its victim as `target`; a recon/bomb names a hex there.
    if !out.contains_key("target") {
        if let Some(v) = map.get("victim").or_else(|| map.get("defender")) {
            out.insert("target".to_string(), v.clone());
        }
    }
    let mut kind = out.get("type").and_then(|t| t.as_str()).map(str::to_string);
    if kind.as_deref() == Some("assault") {
        if !out.contains_key("assaults") && out.contains_key("attacker") {
            kind = Some("attack".to_string());
            out.insert("type".to_string(), serde_json::Value::String("attack".to_string()));
        } else {
            let assaults = match out.get("assaults") {
                Some(serde_json::Value::Array(items)) => items.clone(),
                _ => vec![serde_json::Value::Object(map.clone())],
            };
            let assaults = assaults
                .into_iter()
                .map(|mut assault| {
                    if let Some(hex) = assault.get("hex").map(hex_value) {
                        assault["hex"] = hex;
                    }
                    assault
                })
                .collect();
            out.insert("assaults".to_string(), serde_json::Value::Array(assaults));
        }
    }
    if kind.as_deref() == Some("airRecon") && !out.contains_key("squadron") {
        if let Some(v) = map.get("unit") {
            out.insert("squadron".to_string(), v.clone());
        }
    }
    // A supply order carries a list of unit ids; accept the singular / alias
    // spellings a model reaches for.
    if kind.as_deref() == Some("supplyOrder") && !out.contains_key("units") {
        for key in [
            "unitIds", "unit_ids", "unit", "unitId", "unit_id", "id", "order", "priority",
        ] {
            if let Some(value) = map.get(key) {
                let list = match value {
                    serde_json::Value::Array(items) => items.clone(),
                    other => vec![other.clone()],
                };
                out.insert("units".to_string(), serde_json::Value::Array(list));
                break;
            }
        }
    }
    // A truck order carries assignments; accept a list under an alias, or a
    // single top-level target, and rewrite unit/points/route spellings.
    if kind.as_deref() == Some("truckOrder") {
        if !out.contains_key("assignments") {
            let mut found = false;
            for key in ["trucks", "truckAssignments", "truck_assignments", "order"] {
                if let Some(value) = map.get(key) {
                    let list = match value {
                        serde_json::Value::Array(items) => items.clone(),
                        other => vec![other.clone()],
                    };
                    out.insert("assignments".to_string(), serde_json::Value::Array(list));
                    found = true;
                    break;
                }
            }
            if !found {
                let mut single = serde_json::Map::new();
                for key in ["unit", "route", "depot", "hex", "points"] {
                    if let Some(value) = out.get(key).cloned() {
                        single.insert(key.to_string(), value);
                    }
                }
                if ["unit", "route", "depot", "hex"]
                    .iter()
                    .any(|key| single.contains_key(*key))
                {
                    out.insert(
                        "assignments".to_string(),
                        serde_json::Value::Array(vec![serde_json::Value::Object(single)]),
                    );
                }
            }
        }
        if let Some(serde_json::Value::Array(items)) =
            out.get("assignments").filter(|v| v.is_array())
        {
            let rewritten: Vec<serde_json::Value> = items
                .iter()
                .map(|item| {
                    let serde_json::Value::Object(fields) = item else {
                        return item.clone();
                    };
                    let mut fields = fields.clone();
                    if !fields.contains_key("unit") {
                        for key in ["unitId", "unit_id", "id"] {
                            if let Some(value) = fields.get(key).cloned() {
                                fields.insert("unit".to_string(), numeric_value(&value));
                                break;
                            }
                        }
                    } else if let Some(value) = fields.get("unit").cloned() {
                        fields.insert("unit".to_string(), numeric_value(&value));
                    }
                    if let Some(points) = fields.get("points").cloned() {
                        fields.insert("points".to_string(), numeric_value(&points));
                    }
                    if !fields.contains_key("route") {
                        for key in ["depot", "hex"] {
                            if let Some(value) = fields.get(key).cloned() {
                                fields.insert("route".to_string(), value);
                                break;
                            }
                        }
                    }
                    if let Some(route) = fields.get("route").cloned() {
                        fields.insert("route".to_string(), hex_value(&route));
                    }
                    serde_json::Value::Object(fields)
                })
                .collect();
            out.insert(
                "assignments".to_string(),
                serde_json::Value::Array(rewritten),
            );
        }
    }
    // Forward dump actions: accept hex/point aliases and numeric strings.
    if kind.as_deref() == Some("buildDump") {
        if let Some(unit) = out.get("unit").cloned() {
            out.insert("unit".to_string(), numeric_value(&unit));
        }
    }
    if kind.as_deref() == Some("declareInitiative") {
        if let Some(value) = map.get("move_first").or_else(|| map.get("first")) {
            out.insert("moveFirst".to_string(), value.clone());
        }
    }
    if kind.as_deref() == Some("convoyOrder") {
        for resource in ["ammo", "fuel", "stores"] {
            let key = format!("{resource}Percent");
            if let Some(percent) = map
                .get(&key)
                .or_else(|| map.get(&format!("{resource}_percent")))
                .or_else(|| map.get(resource))
            {
                out.insert(key, numeric_value(percent));
            }
        }
    }
    if kind.as_deref() == Some("stockDump") {
        if let Some(from) = map
            .get("from")
            .or_else(|| map.get("source"))
            .or_else(|| map.get("fromHex"))
            .cloned()
        {
            out.insert("from".to_string(), hex_value(&from));
        }
        if let Some(to) = map
            .get("to")
            .or_else(|| map.get("dump"))
            .or_else(|| map.get("target"))
            .or_else(|| map.get("hex"))
            .cloned()
        {
            out.insert("to".to_string(), hex_value(&to));
        }
        if let Some(points) = map
            .get("points")
            .or_else(|| map.get("amount"))
            .or_else(|| map.get("supply"))
            .cloned()
        {
            out.insert("points".to_string(), numeric_value(&points));
        }
        // "fuel": true is the older spelling of the resource.
        let resource = map
            .get("resource")
            .or_else(|| map.get("cargo"))
            .and_then(|v| v.as_str())
            .map(str::to_ascii_lowercase)
            .or_else(|| {
                (map.get("fuel").and_then(|v| v.as_bool()) == Some(true))
                    .then(|| "fuel".to_string())
            });
        if let Some(resource) = resource {
            out.insert("resource".to_string(), serde_json::Value::String(resource));
        }
    }
    // A plan names its goal as `goal`, `to` or `target`, and a model that writes
    // "Tobruk" instead of a hex means the objective called Tobruk.
    if matches!(kind.as_deref(), Some("plan") | Some("setPlan")) {
        let goal = map
            .get("goal")
            .or_else(|| map.get("to"))
            .or_else(|| map.get("target"))
            .or_else(|| map.get("destination"))
            .cloned();
        if let Some(goal) = goal {
            out.insert("goal".to_string(), hex_value(&goal));
        }
    }
    // A recon or a bombing run names a hex, so the same "q,r" tolerance applies.
    if matches!(kind.as_deref(), Some("airRecon") | Some("bomb")) {
        if let Some(target) = map.get("target").cloned() {
            out.insert("target".to_string(), hex_value(&target));
        }
    }
    serde_json::Value::Object(out)
}

fn canonical_kind(kind: &str) -> Option<String> {
    let squashed: String = kind
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    let canonical = match squashed.as_str() {
        "move" | "march" | "advance" | "movetounit" | "relocate" => "move",
        "attack" | "engage" | "barrage" => "attack",
        "assault" | "closeassault" | "assaults" => "assault",
        "allocatelosses" | "losses" | "allocate" => "allocateLosses",
        "airrecon" | "recon" | "reconnaissance" | "airreconn" => "airRecon",
        "bomb" | "bombing" | "airbomb" | "bombard" => "bomb",
        // The serde tag is "plan"; the variant is SetPlan.
        "plan" | "setplan" | "intent" | "setobjective" => "plan",
        "supplyorder" | "supplyorders" | "supply" | "supplypriority" => "supplyOrder",
        "truckorder" | "truckorders" | "truckassignment" | "truckassignments" | "truck"
        | "trucks" => "truckOrder",
        "builddump" | "buildsupplydump" | "constructdump" | "dump" => "buildDump",
        "stockdump" | "supplydump" | "movedump" | "movesupply" | "transferstock" => "stockDump",
        "convoyorder" | "convoy" | "convoymix" => "convoyOrder",
        "declareinitiative" | "initiative" | "declare" => "declareInitiative",
        "pass" | "hold" | "skip" => "pass",
        "endturn" | "end" | "done" | "finishturn" => "endTurn",
        _ => return None,
    };
    Some(canonical.to_string())
}

/// A number that may have arrived as a numeric string.
fn numeric_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| value.clone()),
        _ => value.clone(),
    }
}

/// A hex as an object, or as `"q,r"` / `[q, r]`.
fn hex_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => {
            let parts: Vec<i16> = text
                .split(|c: char| c == ',' || c == ' ' || c == ';')
                .filter_map(|p| p.trim().parse::<i16>().ok())
                .collect();
            if parts.len() == 2 {
                return serde_json::json!({"q": parts[0], "r": parts[1]});
            }
            value.clone()
        }
        serde_json::Value::Array(parts) if parts.len() == 2 => {
            match (parts[0].as_i64(), parts[1].as_i64()) {
                (Some(q), Some(r)) => serde_json::json!({"q": q, "r": r}),
                _ => value.clone(),
            }
        }
        _ => value.clone(),
    }
}

fn xml_parameters_to_json(content: &str) -> Option<serde_json::Value> {
    let mut obj = serde_json::Map::new();
    let mut rest = content;
    while let Some(start) = rest.find("<parameter name=\"") {
        let after_name = &rest[start + "<parameter name=\"".len()..];
        let name_end = after_name.find('"')?;
        let name = &after_name[..name_end];
        let after_name = &after_name[name_end + 1..];
        let value_start = after_name.find('>')?;
        let after_value = &after_name[value_start + 1..];
        let value_end = after_value.find("</parameter>")?;
        let raw_value = &after_value[..value_end];
        let value = serde_json::from_str(raw_value)
            .unwrap_or_else(|_| serde_json::Value::String(raw_value.to_string()));
        obj.insert(name.to_string(), value);
        rest = &after_value[value_end + "</parameter>".len()..];
    }
    if obj.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(obj))
    }
}

#[cfg(test)]
mod tests {
    use super::{build_user_prompt, build_user_prompt_with_time, parse_action};
    use cna_engine::Action;
    use std::time::Duration;

    #[test]
    fn memory_block_renders_as_its_own_section() {
        let prompt = build_user_prompt("{}", None, Some("[MEMORY]\n- log: a move was refused"));
        assert!(prompt.starts_with("Observation:\n{}"));
        assert!(prompt.contains(
            "## What you remember from your own past games\n[MEMORY]\n- log: a move was refused"
        ));

        // No context (or only whitespace) leaves the prompt exactly as it was.
        assert_eq!(build_user_prompt("{}", None, None), "Observation:\n{}");
        assert_eq!(build_user_prompt("{}", None, Some("  \n ")), "Observation:\n{}");
    }

    #[test]
    fn a_limited_turn_tells_the_model_how_long_it_has() {
        let prompt = build_user_prompt_with_time("{}", None, None, Some(Duration::from_secs(30)));
        assert!(prompt.contains("You have 30 seconds left to complete this turn"));
        assert_eq!(
            build_user_prompt_with_time("{}", None, None, None),
            "Observation:\n{}"
        );
    }

    #[test]
    fn parses_clean_json() {
        assert!(matches!(parse_action("{\"type\":\"pass\"}").unwrap(), Action::Pass));
    }

    #[test]
    fn parses_markdown_fenced_json() {
        let content = "```json\n{\"type\":\"pass\"}\n```";
        assert!(matches!(parse_action(content).unwrap(), Action::Pass));
    }

    #[test]
    fn parses_term_wrapped_json() {
        let content = "<term>{\"type\":\"endTurn\"}</termml>";
        assert!(matches!(parse_action(content).unwrap(), Action::EndTurn));
    }

    #[test]
    fn parses_xml_parameter_output() {
        let content = "<types>\n<parameter name=\"type\">attack</parameter>\n<parameter name=\"attacker\">10</parameter>\n<parameter name=\"target\">3</parameter>\n</types>";
        let action = parse_action(content).unwrap();
        match action {
            Action::Attack {
                attacker,
                target,
                air_support,
            } => {
                assert_eq!(attacker, 10);
                assert_eq!(target, 3);
                assert!(air_support.is_empty());
            }
            other => panic!("expected Attack, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod assault_parsing_tests {
    use super::*;

    fn parsed(value: serde_json::Value) -> Action {
        serde_json::from_value(normalize_action(&value)).unwrap()
    }

    #[test]
    fn assaults_are_read_in_the_forms_models_write() {
        let old = parsed(serde_json::json!({"type": "assault", "attacker": 3, "target": 9}));
        assert!(matches!(old, Action::Attack { attacker: 3, target: 9, .. }));
        for value in [
            serde_json::json!({"type": "assault", "assaults": [{"hex": "4,5", "attackers": [{"unit": 3}]}]}),
            serde_json::json!({"type": "assault", "hex": [4, 5], "attackers": [{"unit": 3}]}),
        ] {
            let Action::Assault { assaults } = parsed(value) else {
                panic!("not an assault");
            };
            assert_eq!(assaults[0].hex, cna_engine::Hex { q: 4, r: 5 });
        }
    }
}
