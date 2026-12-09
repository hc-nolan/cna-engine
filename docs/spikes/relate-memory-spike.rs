use relate::Database;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

/// serde_json -> relate::Value, so statements can be parameterised with `json!`.
fn value(v: &serde_json::Value) -> relate::Value {
    use serde_json::Value as J;
    match v {
        J::Null => relate::Value::Null,
        J::Bool(b) => relate::Value::Bool(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => relate::Value::Int(i),
            None => relate::Value::Float(n.as_f64().unwrap_or_default()),
        },
        J::String(s) => relate::Value::String(s.as_str().into()),
        J::Array(xs) => relate::Value::List(Arc::new(xs.iter().map(value).collect())),
        J::Object(m) => relate::Value::map(m.iter().map(|(k, x)| (k.clone(), value(x))).collect::<BTreeMap<_, _>>()),
    }
}

fn params(v: serde_json::Value) -> BTreeMap<String, relate::Value> {
    match v {
        serde_json::Value::Object(m) => m.iter().map(|(k, x)| (k.clone(), value(x))).collect(),
        _ => BTreeMap::new(),
    }
}


/// One statement per call: `conn.query` runs a single statement, so a script of
/// several (constraints, then writes) is split and run in order.
fn split_script(script: &str) -> Vec<String> {
    script
        // Split at a statement-terminating `;` at end of line. None of our
        // statements carry a `;` inside a string literal; a memory layer that
        // lets models write Cypher would need a real splitter.
        .split(";\n")
        .map(|piece| piece.trim().trim_end_matches(';').trim().to_string())
        .filter(|piece| !piece.is_empty())
        .collect()
}

fn run_script(conn: &mut relate::Connection, script: &str) -> relate::Result<()> {
    for statement in split_script(script) {
        conn.query(&statement)?;
    }
    Ok(())
}

const SCHEMA: &str = "
CREATE CONSTRAINT entity_key IF NOT EXISTS FOR (e:Entity) REQUIRE e.key IS UNIQUE;
CREATE CONSTRAINT episode_id IF NOT EXISTS FOR (ep:Episode) REQUIRE ep.id IS UNIQUE;
CREATE CONSTRAINT fact_id IF NOT EXISTS FOR (f:Fact) REQUIRE f.id IS UNIQUE;
CREATE INDEX fact_slot IF NOT EXISTS FOR (f:Fact) ON (f.slot);
CREATE VECTOR INDEX fact_embedding IF NOT EXISTS
  FOR (f:Fact) ON (f.embedding) WITH [f.closedAt]
  OPTIONS {indexConfig: {`vector.dimensions`: 4, `vector.similarity_function`: 'cosine'}}
";

const WRITE: &str = "
MERGE (ep:Episode {id: $episode.id})
  ON CREATE SET ep.session = $episode.session, ep.kind = $episode.kind,
                ep.at = datetime($episode.at), ep.text = $episode.text
WITH ep
UNWIND $mentions AS m
MERGE (e:Entity {key: m.key}) ON CREATE SET e.name = m.name
MERGE (ep)-[:MENTIONS]->(e);

UNWIND $facts AS f
MATCH (ep:Episode {id: $episode.id})
MERGE (x:Fact {id: f.id})
  ON CREATE SET x.text = f.text, x.slot = f.slot,
                x.validFrom = datetime(f.validFrom), x.recordedAt = ep.at,
                x.embedding = vector(f.embedding, 4, FLOAT32)
MERGE (x)-[:FROM]->(ep)
WITH x, f
UNWIND f.about AS key
MERGE (e:Entity {key: key})
MERGE (x)-[:ABOUT]->(e);

UNWIND $facts AS f
MATCH (new:Fact {id: f.id})
MATCH (old:Fact)
WHERE old.slot = new.slot AND old <> new AND old.closedAt IS NULL
  AND old.recordedAt <= new.recordedAt
SET old.validTo = new.validFrom, old.closedAt = new.recordedAt
MERGE (new)-[:SUPERSEDES]->(old)
RETURN new.text AS current, old.text AS replaced
";

const RECALL: &str = "
MATCH (f:Fact)
SEARCH f IN (VECTOR INDEX fact_embedding FOR $vector WHERE f.closedAt IS NULL LIMIT $k) SCORE AS score
MATCH (f)-[:FROM]->(ep:Episode)
RETURN f.text AS memory, round(score, 4) AS score,
       COLLECT { MATCH (f)-[:ABOUT]->(e:Entity) RETURN e.name ORDER BY e.name } AS about,
       ep.kind AS learnedFrom, ep.text AS evidence
ORDER BY score DESC
";

fn main() -> relate::Result<()> {
    let db = Database::open("./player.rl")?;
    let mut conn = db.connect()?;
    run_script(&mut conn, SCHEMA)?;
    println!("schema ok");

    // GT3: the agent learns the Axis convoy schedule the hard way.
    let p = params(json!({
        "episode": {"id": "gt3/axis/movement", "session": "game-42", "kind": "turn",
                    "at": "1940-12-21T00:00:00Z",
                    "text": "GT3: 7th Armoured pushed to C4023, ran dry, lost a strength point."},
        "mentions": [{"key": "unit/cw/7th-armoured", "name": "7th Armoured"},
                     {"key": "hex/C4023", "name": "C4023"}],
        "facts": [{"id": "fact/range/7th-armoured",
                   "text": "7th Armoured can outrun its supply line: beyond 4 hexes from a stocked depot it drops a strength point per turn.",
                   "slot": "unit/cw/7th-armoured/supply-range",
                   "validFrom": "1940-12-21T00:00:00Z",
                   "about": ["unit/cw/7th-armoured"],
                   "embedding": [0.9, 0.1, 0.0, 0.2]}]
    }));
    let mut superseded = 0usize;
    for statement in split_script(WRITE) {
        superseded += conn.query_with_params(&statement, p.clone())?.rows.len();
    }
    println!("write 1 ok ({superseded} supersessions)");

    // GT6: corrected by measurement — the real limit is 3 hexes in rough ground.
    let p = params(json!({
        "episode": {"id": "gt6/allied/rear", "session": "game-42", "kind": "turn",
                    "at": "1941-01-11T00:00:00Z",
                    "text": "GT6: resupply failed at C4023 through rough ground; the range is 3 hexes, not 4."},
        "mentions": [{"key": "hex/C4023", "name": "C4023"}],
        "facts": [{"id": "fact/range/7th-armoured-2",
                   "text": "7th Armoured's supply range is 3 hexes, not 4: rough ground costs a depot hex of reach.",
                   "slot": "unit/cw/7th-armoured/supply-range",
                   "validFrom": "1941-01-11T00:00:00Z",
                   "about": ["unit/cw/7th-armoured"],
                   "embedding": [0.88, 0.12, 0.02, 0.22]}]
    }));
    for statement in split_script(WRITE) {
        for row in conn.query_with_params(&statement, p.clone())?.rows {
            println!("superseded: {:?} <- {:?}", row[0].as_string(), row[1].as_string());
        }
    }

    // Recall by meaning: "how far can this unit go from a depot?"
    let p = params(json!({"vector": [0.87, 0.13, 0.01, 0.21], "k": 3}));
    let r = conn.query_with_params(RECALL, p)?;
    for row in &r.rows {
        println!(
            "recall score={:?} about={}\n   {}\n   evidence: {}",
            row[1].as_number(),
            row[2].to_json_plain(),
            row[0].as_string().unwrap_or(""),
            row[4].as_string().unwrap_or("")
        );
    }

    Ok(())
}
