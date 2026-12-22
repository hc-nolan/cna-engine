# Learnings — cna-engine

Standing rules this repo has paid for. Dated history and one-off incidents live in
`LEARNINGS-ARCHIVE.md`; search that file when a task touches an old area.

## Tooling

- Rebuild before measuring: `scripts/*.sh` reuse `./target/release/cna-bench` when it
  exists, so after an engine change run `cargo build --release --workspace` or the gate
  silently reports the old binary's numbers.
- To see what a scenario actually deploys, use the examples rather than the scenario
  source: `cargo run -p cna-engine --example export-scene -- <id>` (map, sites, roster
  as JSON), `--example supply-debug -- <id>` (who is out of supply and how far the
  nearest depot is), `--example blocked-debug -- <id> [turns]` (who has an empty move
  menu and what their six neighbours are).

## Rules and setup

- A unit with an empty move menu is refused every week its plan names a destination, and
  the refusal looks like the model's fault. Check the setup first: a printed hex can land
  on an impassable cell or a one-hex land pocket, and a mobile unit out of supply loses
  its water and then cannot move to reach any.
- `Site` on a map hex is one of depot/objective/`DepotObjective`; Tobruk, Bardia, Sollum
  and Alexandria are both, and losing the depot silently starves the army standing on it.
- Supply reach is a truck-CP haul budget, not a radius: the rulebook gives no radius, but
  its victory clauses put numbers on supply routes (≤60 CP Commonwealth, ≤90 Axis).
- Strength and unit granularity for a transcribed scenario: one counter per formation a
  player orders, sub-units folded into the parent, HQ remnants whose brigades are printed
  separately are *not* encoded (that double-books the troops).

## Data transcription

- The archive.org rulebook scan: `leaf = printed page + 50`,
  `https://archive.org/download/campaign-for-north-africa/page/n<leaf>.jpg`. The djvu OCR
  cannot be encoded from; a fresh tesseract run on a 150%-scaled page is decent, and the
  page image decides coordinates.
