//! What a player's model calls used: tokens, time and money.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The tokens of one model call, as the provider counted them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// Everything sent, cached or not.
    pub input: u64,
    /// The part of `input` that was read from a cache.
    pub cached: u64,
    /// Everything written, reasoning included.
    pub output: u64,
    /// The part of `output` that was reasoning.
    pub reasoning: u64,
    /// USD, for providers that say what they charged.
    pub cost: Option<f64>,
}

impl Usage {
    /// From a chat-completions `usage` object. `None` when it counts nothing.
    pub(crate) fn from_openai(usage: &Value) -> Option<Usage> {
        Some(Usage {
            input: usage["prompt_tokens"].as_u64()?,
            cached: usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
            output: usage["completion_tokens"].as_u64().unwrap_or(0),
            reasoning: usage["completion_tokens_details"]["reasoning_tokens"].as_u64().unwrap_or(0),
            cost: usage["cost"].as_f64(),
        })
    }

    /// From an Anthropic `usage` object. A stream sends several, each with the
    /// running count of the fields it has, so later ones go over earlier ones.
    pub(crate) fn update_anthropic(seen: &mut Value, usage: &Value) {
        let Some(fields) = usage.as_object() else { return };
        if !seen.is_object() {
            *seen = Value::Object(Default::default());
        }
        for (key, value) in fields.iter().filter(|(_, v)| !v.is_null()) {
            seen[key] = value.clone();
        }
    }

    pub(crate) fn from_anthropic(usage: &Value) -> Option<Usage> {
        let count = |key: &str| usage[key].as_u64().unwrap_or(0);
        let fresh = usage["input_tokens"].as_u64()?;
        let cached = count("cache_read_input_tokens");
        Some(Usage {
            input: fresh + cached + count("cache_creation_input_tokens"),
            cached,
            output: count("output_tokens"),
            reasoning: usage["output_tokens_details"]["thinking_tokens"].as_u64().unwrap_or(0),
            cost: None,
        })
    }
}

/// One player's model calls over a game, added up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SeatUsage {
    /// Requests made to the model. A week can take several: refused orders, a
    /// plan that could not be read.
    pub agent_turns: u32,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    /// Time spent waiting for the model.
    pub model_ms: u64,
    /// USD. Absent when any call could not be priced, because a partial sum
    /// would make a player look cheap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Some of the cost is from list prices rather than what was charged.
    pub estimated: bool,
    /// Calls the provider gave no token count for; the counts leave them out.
    pub uncounted: u32,
    /// Calls with a token count but no known price.
    pub unpriced: u32,
}

impl SeatUsage {
    /// Add one call. `price` is the list price, used when the provider did not
    /// say what it charged or said $0; `at` is when the call ended, in Unix seconds.
    pub fn add(&mut self, usage: Option<Usage>, ms: u64, price: Option<&Price>, at: u64) {
        self.agent_turns += 1;
        self.model_ms += ms;
        let Some(usage) = usage else {
            self.uncounted += 1;
            return;
        };
        self.input_tokens += usage.input;
        self.cached_tokens += usage.cached;
        self.output_tokens += usage.output;
        self.reasoning_tokens += usage.reasoning;
        // Subscription gateways report every call as $0. The list price says
        // what those tokens are worth, which is what compares players.
        let charged = usage.cost.filter(|cost| *cost > 0.0);
        self.estimated |= charged.is_none() && price.is_some();
        match charged.or_else(|| price.map(|p| p.cost(&usage, at))).or(usage.cost) {
            Some(cost) if self.unpriced == 0 => {
                self.cost_usd = Some(self.cost_usd.unwrap_or(0.0) + cost);
            }
            Some(_) => {}
            None => {
                self.unpriced += 1;
                self.cost_usd = None;
            }
        }
    }
}

/// Both players' [`SeatUsage`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameUsage {
    pub allied: SeatUsage,
    pub axis: SeatUsage,
}

impl GameUsage {
    pub fn seat(&mut self, side: cna_engine::Side) -> &mut SeatUsage {
        match side {
            cna_engine::Side::Allied => &mut self.allied,
            cna_engine::Side::Axis => &mut self.axis,
        }
    }
}

/// A model's list price, in USD per million tokens.
#[derive(Debug, Clone, PartialEq)]
pub struct Price {
    input: f64,
    cached: f64,
    output: f64,
    /// Conditions on the time of day, and what each multiplies the price by.
    multipliers: Vec<(Value, f64)>,
}

impl Price {
    /// Find `model` in a gateway's `/models` listing, if that listing has prices.
    pub fn from_listing(listing: &Value, model: &str) -> Option<Price> {
        let entry = listing["data"].as_array()?.iter().find(|m| m["id"] == model)?;
        let text = &entry["cost"]["text"];
        let input = text["input"]["price"].as_f64()?;
        Some(Price {
            input,
            cached: text["input"]["cache"]["read"].as_f64().unwrap_or(input),
            output: text["output"]["price"].as_f64()?,
            multipliers: entry["cost"]["multipliers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| Some((m["when"].clone(), m["factor"].as_f64()?)))
                .collect(),
        })
    }

    fn cost(&self, usage: &Usage, at: u64) -> f64 {
        let cached = usage.cached.min(usage.input);
        let base = (usage.input - cached) as f64 * self.input
            + cached as f64 * self.cached
            + usage.output as f64 * self.output;
        let factor: f64 = self
            .multipliers
            .iter()
            .filter(|(when, _)| holds(when, at))
            .map(|(_, factor)| factor)
            .product();
        base * factor / 1_000_000.0
    }
}

/// Whether a listing's `when` is true at `at`. A condition this does not know
/// is not true.
fn holds(when: &Value, at: u64) -> bool {
    const DAYS: [&str; 7] = ["thu", "fri", "sat", "sun", "mon", "tue", "wed"]; // 1970-01-01 was a Thursday
    let day = DAYS[(at / 86_400 % 7) as usize];
    let clock = format!("{:02}:{:02}", at / 3600 % 24, at / 60 % 60);
    let Some(conditions) = when.as_object().filter(|c| !c.is_empty()) else {
        return false;
    };
    conditions.iter().all(|(key, value)| match key.as_str() {
        "all" => value.as_array().is_some_and(|all| all.iter().all(|w| holds(w, at))),
        "any" => value.as_array().is_some_and(|any| any.iter().any(|w| holds(w, at))),
        "utc_days" => value["in"].as_array().is_some_and(|days| days.iter().any(|d| d == day)),
        "utc_hours" => value.as_object().is_some_and(|bounds| {
            bounds.iter().all(|(bound, time)| match (bound.as_str(), time.as_str()) {
                ("gte", Some(time)) => clock.as_str() >= time,
                ("lt", Some(time)) => clock.as_str() < time,
                _ => false,
            })
        }),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Monday 2026-12-21, 00:00 UTC.
    const MONDAY: u64 = 1_797_811_200;

    fn listing() -> Value {
        json!({"data": [
            {"id": "no-price"},
            {"id": "flash", "cost": {
                "text": {"input": {"price": 1.0, "cache": {"read": 0.1}}, "output": {"price": 4.0}},
                "multipliers": [{"factor": 2, "when": {
                    "utc_days": {"in": ["mon", "tue"]},
                    "any": [
                        {"all": [{"utc_hours": {"gte": "01:00"}}, {"utc_hours": {"lt": "04:00"}}]},
                        {"all": [{"utc_hours": {"gte": "06:00"}}, {"utc_hours": {"lt": "10:00"}}]}
                    ]
                }}]
            }}
        ]})
    }

    fn used() -> Usage {
        Usage { input: 1_000_000, cached: 500_000, output: 250_000, reasoning: 200_000, cost: None }
    }

    #[test]
    fn a_price_counts_the_cache_and_the_hour() {
        let price = Price::from_listing(&listing(), "flash").unwrap();
        let hour = 3600;
        let at = |time: u64| price.cost(&used(), time);
        assert!((at(MONDAY) - 1.55).abs() < 1e-9);
        assert!((at(MONDAY + hour) - 3.1).abs() < 1e-9);
        assert!((at(MONDAY + 4 * hour) - 1.55).abs() < 1e-9);
        assert!((at(MONDAY + 9 * hour) - 3.1).abs() < 1e-9);
        assert!((at(MONDAY - 24 * hour + hour) - 1.55).abs() < 1e-9, "Sunday");
        assert_eq!(Price::from_listing(&listing(), "no-price"), None);
        assert_eq!(Price::from_listing(&json!([]), "flash"), None);
    }

    #[test]
    fn one_call_without_a_price_leaves_the_total_unknown() {
        let price = Price::from_listing(&listing(), "flash");
        let mut seat = SeatUsage::default();
        seat.add(Some(used()), 1500, price.as_ref(), MONDAY);
        seat.add(Some(Usage { cost: Some(0.45), ..used() }), 500, price.as_ref(), MONDAY);
        assert!((seat.cost_usd.unwrap() - 2.0).abs() < 1e-9);
        assert!(seat.estimated);
        seat.add(None, 10, price.as_ref(), MONDAY);
        assert!(seat.cost_usd.is_some());
        assert_eq!((seat.agent_turns, seat.uncounted, seat.model_ms), (3, 1, 2010));
        assert_eq!((seat.input_tokens, seat.output_tokens), (2_000_000, 500_000));
        seat.add(Some(used()), 10, None, MONDAY);
        seat.add(Some(used()), 10, price.as_ref(), MONDAY);
        assert_eq!((seat.cost_usd, seat.unpriced), (None, 1));
    }

    #[test]
    fn a_call_reported_as_free_counts_at_its_list_price() {
        let price = Price::from_listing(&listing(), "flash");
        let free = Usage { cost: Some(0.0), ..used() };
        let mut seat = SeatUsage::default();
        seat.add(Some(free), 10, price.as_ref(), MONDAY);
        assert!((seat.cost_usd.unwrap() - 1.55).abs() < 1e-9);
        assert!(seat.estimated);
        let mut unlisted = SeatUsage::default();
        unlisted.add(Some(free), 10, None, MONDAY);
        assert_eq!((unlisted.cost_usd, unlisted.estimated, unlisted.unpriced), (Some(0.0), false, 0));
    }

    #[test]
    fn anthropic_counts_grow_over_a_stream() {
        let mut seen = Value::Null;
        Usage::update_anthropic(&mut seen, &json!({"input_tokens": 10, "cache_read_input_tokens": 5,
            "cache_creation_input_tokens": 2, "output_tokens": 1}));
        Usage::update_anthropic(&mut seen, &json!({"input_tokens": null, "output_tokens": 40,
            "output_tokens_details": {"thinking_tokens": 30}}));
        Usage::update_anthropic(&mut seen, &Value::Null);
        assert_eq!(
            Usage::from_anthropic(&seen),
            Some(Usage { input: 17, cached: 5, output: 40, reasoning: 30, cost: None })
        );
        assert_eq!(Usage::from_anthropic(&Value::Null), None);
    }
}
