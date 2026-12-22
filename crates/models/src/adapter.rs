//! The [`Agent`] trait and provider registry.

use crate::watch::Watcher;
use async_trait::async_trait;
use cna_engine::{Action, ActionError, Observation};
use serde::{Deserialize, Serialize};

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
    /// way to it. Defaults to `CNA_REASONING_EFFORT`, else `minimal`.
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
You receive a JSON observation and respond with a JSON ARRAY of actions - your whole plan for this week, in order. Move several units, attack, recon, then endTurn. Raw JSON only, no prose, no fences.

WHAT WINNING MEANS
The observation's `victory` says exactly how this game is judged; read it first. In most scenarios the side holding more named objectives at the final turn wins and a tie is a draw: there, holding an objective you already hold is worth nothing and taking one your opponent holds is worth two. Other scenarios score places by points, or name the places each side must hold, and then only a unit in supply standing on the place counts. Objectives change hands only when a unit stands on the hex, and they do not change back on their own. Check `objectives`: each carries a `name`, who `held_by`, and `distance` from your nearest unit. If you spend a week without moving toward an objective you hold fewer of, you are losing ground.

HOW A WEEK WORKS
One week is three Operations Stages; initiative is rolled per stage, so a turn may give you one stage or three. Supply, fuel evaporation and attrition are weekly. Movement and combat points reset each stage. Plan the week, not a single order.

WHAT YOUR UNITS ARE
- Movement points (`movement`) are the week's budget; terrain costs vary; a unit that is out of supply moves at half rate and loses strength every week.
- `fuel` is for vehicles only; it evaporates (6% a week, 9% for Commonwealth) and a vehicle with no fuel cannot move. Infantry marches on its feet.
- `water` is a separate stock; a vehicle with no water cannot move either. Italian units also draw water for pasta.
- `ammo` is needed to attack; `missions` are air sorties.
- `organization` and `morale` shift the assault columns: close assault favours the bigger formation and the better morale, and a 2:1 raw-strength edge is +2 columns.
- Assault can leave units `contact: true` (engaged): an engaged unit cannot move, only attack. Do not order it to move - it will be refused, and the refusal is not a hint that a different hex would work.
- A unit attacks once per week. Combat is not free - a 1:1 assault on a dug-in defender is how a division disappears.

HOW TO ACTUALLY PLAY IT
- Mass before you attack. Two weak units attacking separately lose to one attacking together.
- Do not outrun supply: a unit far from a stocked port is a unit that cannot move next week.
- Recon before you commit; you only see enemy units your own units or aircraft have found.
- Every move should serve a goal - take an objective, close on an enemy, or shorten your supply line. A unit that shuffles between the same two hexes week after week is a unit you are wasting.

YOUR PLANS
Each of your units can carry a standing intent: `{"type":"plan","unit":N,"goal":<hex>,"note":"1st Armoured: Tobruk, then hold"}`. It costs nothing, it is never refused, and it is echoed back in `plans` every week - with the hex's name, how many hexes the unit still has to go, and the week you wrote it - until you replace it or the unit is destroyed.
This exists because a week is short and a campaign is long. Without a plan, each week starts from nothing and a unit re-decides its direction from scratch; that is how a unit spends eleven weeks walking between the same three hexes. With a plan, the week's job is "get three hexes closer", and `moves` is aimed at the plan: `toward` becomes your plan's hex and `gain` counts hexes closed on it.
Write plans at the start of a game and change them when the situation does - an objective taken, a supply line cut, a unit mauled. A plan you never revise is as bad as no plan.
- A unit that does not appear in `moves` cannot move this week (engaged, dry, or boxed in). Do not order it to move; nothing about the destination will make it legal.
- The observation carries `moves`: for each of your units, up to twelve destinations it can reach this week, each with `to` (the hex it ends on), `cp` and `fuel` cost, and `toward`/`gain` (the objective it closes on, and by how many hexes). Send `{"type":"move","unit":N,"to":<hex>}` and the engine plots the route; if the hex is taken by the time your order is applied, the unit stops as close to it as it can get this week. A hex that is not on the menu is usually sea, mountain or out of reach - that is what gets refused.

ACTION VARIANTS (hexes are {"q":int,"r":int} axial coordinates)
- {"type":"move","unit":<unitId>,"to":<hex>}   the destination decides; the engine finds the route.
- {"type":"plan","unit":<unitId>,"goal":<hex>,"note":"<one line>"}   write down what this unit is doing. Free, never refused for game reasons, and echoed in `plans` every week until you replace it.
- {"type":"attack","attacker":<unitId>,"target":<unitId>,"airSupport":[<airUnitId>,...]}  attacker adjacent (artillery 1-2 hexes); target visible.
- {"type":"airRecon","squadron":<airUnitId>,"target":<hex>}  reveals enemy units in and around the hex.
- {"type":"bomb","squadron":<airUnitId>,"target":<hex>}  bombs a depot (disrupts supply) or pins enemies; enemy air within 15 hexes may scramble.
- {"type":"pass"}
- {"type":"endTurn"}   end the week when you are finished.

Keep the plan to the actions that matter: 3 to 8. A longer plan is not a better one, and every action is checked against the rules.

READING THE OBSERVATION
- `theatre` is the map as glyphs, one character per cell: `~` sea, `.` open desert, `^` rough going, `#` mountain or city, `$` a port or depot, `*` an objective nobody holds, `O` an objective you hold, `@` one the enemy holds, `A` your units, `x` enemy units. This is the picture to reason from.
- `terrain` is the same map at full resolution if you need exact hexes: terrain row = r - terrainOrigin[0], column = q + (r - (r&1))/2 - terrainOrigin[1]. Codes: S sea, . clear, D desert, G rough, M mountain, L salt marsh, B rock, F vegetation, A delta, W swamp, E escarpment, R road, T track, C coast, O oasis, V village, K city.
- `role_views` partitions your units by staff role. You are the whole staff.

IMPORTANT: Respond with raw JSON only - no XML, no markdown code fences, no HTML/XML tags, no surrounding prose."#;

pub fn build_user_prompt(
    obs_json: &str,
    feedback: Option<&ActionError>,
    context: Option<&str>,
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
    s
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
    let trimmed = content.trim();
    // 1. Direct array, then the same array with alias fields rewritten.
    if let Ok(actions) = serde_json::from_str::<Vec<Action>>(trimmed) {
        if !actions.is_empty() {
            return Ok(actions);
        }
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(actions) = actions_from_value(&value) {
            return Ok(actions);
        }
    }
    // 2. Single action object → wrap in a one-element plan.
    if let Ok(action) = serde_json::from_str::<Action>(trimmed) {
        return Ok(vec![action]);
    }
    // 3. First `[...]` embedded in noise.
    if let (Some(start), Some(end)) = (content.find('['), content.rfind(']')) {
        if end > start {
            if let Ok(actions) = serde_json::from_str::<Vec<Action>>(&content[start..=end]) {
                if !actions.is_empty() {
                    return Ok(actions);
                }
            }
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&content[start..=end]) {
                if let Some(actions) = actions_from_value(&value) {
                    return Ok(actions);
                }
            }
        }
    }
    // 4. First `{...}` embedded in noise → single action.
    if let (Some(start), Some(end)) = (content.find('{'), content.rfind('}')) {
        if end > start {
            if let Ok(action) = serde_json::from_str::<Action>(&content[start..=end]) {
                return Ok(vec![action]);
            }
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&content[start..=end]) {
                if let Some(actions) = actions_from_value(&value) {
                    return Ok(actions);
                }
            }
        }
    }
    // 5. XML `<parameter>` form → single action.
    if let Some(v) = xml_parameters_to_json(content) {
        if let Ok(action) = serde_json::from_value(v) {
            return Ok(vec![action]);
        }
    }
    let snippet: String = content.chars().take(120).collect();
    Err(ModelError::Parse(format!("no valid action plan in: {snippet}…")))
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
    let kind = out.get("type").and_then(|t| t.as_str()).map(str::to_string);
    if kind.as_deref() == Some("airRecon") && !out.contains_key("squadron") {
        if let Some(v) = map.get("unit") {
            out.insert("squadron".to_string(), v.clone());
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
        "attack" | "assault" | "engage" => "attack",
        "airrecon" | "recon" | "reconnaissance" | "airreconn" => "airRecon",
        "bomb" | "bombing" | "airbomb" | "bombard" => "bomb",
        // The serde tag is "plan"; the variant is SetPlan.
        "plan" | "setplan" | "intent" | "setobjective" => "plan",
        "pass" | "hold" | "skip" => "pass",
        "endturn" | "end" | "done" | "finishturn" => "endTurn",
        _ => return None,
    };
    Some(canonical.to_string())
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
    use super::{build_user_prompt, parse_action};
    use cna_engine::Action;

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
