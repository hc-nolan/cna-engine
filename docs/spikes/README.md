# Spikes

Throwaway-but-kept experiments that settled a question. Nothing here is built by
CI; each file's header says what it proved.

## `relate-memory-spike.rs` — Relate 1.6.0 embedded, from Rust

Run it with `cargo run` from a scratch crate with `relate` and `serde_json`:

```bash
mkdir -p /tmp/relate-spike/src && cd /tmp/relate-spike
cargo init --name relate-spike && cargo add relate serde_json
cp <this repo>/docs/spikes/relate-memory-spike.rs src/main.rs
cargo run
```

It builds one store file (`player.rl`, ~24 KB) holding a mini game memory — an
episode, a fact about a unit's supply range, a later correction of that fact, and
a recall by embedding — and prints:

```
schema ok
write 1 ok (0 supersessions)
superseded: Some("7th Armoured's supply range is 3 hexes, not 4: …") <- Some("7th Armoured can outrun its supply line: …")
recall score=Some(0.9999) about=["7th Armoured"]
   7th Armoured's supply range is 3 hexes, not 4: …
   evidence: GT6: resupply failed at C4023 through rough ground; the range is 3 hexes, not 4.
```

### What it settled

1. **The crate embeds cleanly.** `relate::Database::open("player.rl")` creates a
   single-file store; `db.connect()` gives a `Connection`; every call is
   synchronous. No server, no signup — good for one store per player.
2. **`query()` runs exactly one statement.** A `;`-separated script fails at the
   second statement (`parse error: unexpected token "CREATE"`). Multi-statement
   work has to be split and run in order (see `split_script`). The skill's
   "three statements in one script" is a CLI/skill convention, not the crate API.
3. **Values are `Arc`-wrapped, so build params from JSON.** `Value::String(Arc<str>)`,
   `Value::List(Arc<Vec<Value>>)`, `Value::map(entries)`. There is no
   `From<serde_json::Value>`, so a 20-line recursive converter (in the spike)
   plus `json!` is the ergonomic path. Reading results: `as_string()`,
   `as_int()`, `as_number()`, and `to_json_plain()` for lists/maps.
4. **Constraints, range index and vector index all exist** with the documented
   syntax, including `WITH [f.closedAt]` and
   `OPTIONS {indexConfig: {`vector.dimensions`: 4, `vector.similarity_function`: 'cosine'}}`.
5. **Supersession works as advertised.** Writing a second fact in the same `slot`
   closed the first (`validTo`, `closedAt`) and linked `(:Fact)-[:SUPERSEDES]->(:Fact)`.
6. **Vector recall honours the in-index filter.** `SEARCH f IN (VECTOR INDEX …
   WHERE f.closedAt IS NULL LIMIT $k)` SCORE AS score returned only the corrected
   fact, with its episode as evidence — the closed fact never counted against
   `k`. This is the recall shape a memory layer wants.

Not yet tried: transactions, `relate serve --mcp`, embeddings from a real model
(the spike uses 4-dimension vectors so the output is stable), and full-text
fusion (`relate-graphrag` skill).
