# Engine design: units, turn structure, agent orders

Status: approved 2026-12-30. Stacking, assaults by several units and loss allocation are in (CNA-56,
CNA-60), at counter level; elements are not.
Section numbers are rulebook cases.

## 1. Units

**Today:** one counter per formation, ratings aggregated from roster rows (`ob.rs`,
`ob-aliases.tsv`), one unit per hex.

**Proposed:** every roster row is a unit (an *element*) in the engine. A counter on the map
(a *piece*) is an unattached element plus everything attached to it (§19.12).

| Element | Piece (derived, never stored) |
| --- | --- |
| TOE per weapon, max TOE, ratings, stacking value | CPA = lowest of its elements (§6.15) |
| morale, cohesion, CP spent (§6.29) | cohesion and morale from the largest unit (§6.27) |
| `assigned_to`, `attached_to` (§19.11–19.13) | stacking value, one level lower if a shell (§9.26–9.28) |
| ammo, fuel, water, stores | hex, contact/engaged, reserve status |

`UnitId` stays. A piece is addressed by the id of its top element, so actions and the web
view change less.

**Stacking (§9):** several pieces per hex. Limits from the §8.37 chart (6; road/track 5;
mountain 3; major city 8), checked at the end of each movement segment and of the stage.
Moving through friends is free, with the road limit of §9.33. Zero-point cases: garrisons,
AA in cities and airfields, unmotorised 0+ guns (§9.16). At most five loose companies (§9.25).

**Data:**

- `elements.tsv`: converted once from `docs/data/ob-sample*.md`, then the source of truth.
- `scenarios/<id>.tsv`: element, assigned to, attached to, hex, TOE as printed for that
  scenario (§61.31 and so on), arrival Game-Turn and Operations Stage (§4.43a–b).
- A converter drafts the scenario files from today's aliases; CNA-99 to 102 correct them.
- A missing rating is a load error. `estimate_fallback` (averaged ratings) goes. The
  Sirte, Marmarica and Cirene sheets are on page 4 of SPI's September 1979 errata, which
  overrides the rulebook and charts.

## 2. Turn structure

One Operations Stage, following §5.2:

1. Initiative declaration: the holder chooses to be Player A or B.
2. Player A: organisation (attach, detach), then reserve designation (§18.12).
3. Repeat while A wishes:
   - **Movement:** A moves pieces one at a time. B may react (§8.5).
   - (Breakdown: a placeholder until CNA-71.)
   - **Combat:** gun positions; barrage; B's retreat before assault; secret force
     assignment by both; anti-armour (simultaneous); close assaults in A's order.
   - **Reserve release** (§18.23–18.25).
4. A: truck convoys, rail, repair, patrols.
5. Player B does steps 2 to 4.

**Engine shape.** `GameState` holds the *pending request*: which side owes which decision.
An action is valid only for the current request. Secret and simultaneous choices are
collected from both sides before anything resolves. This replaces the single `active` side
and fixed phase order.

**CP (CNA-50).** Spent per element per stage, across both players' portions (§6.14). Today
`reset_stage` refills the side whose portion is starting, which would erase what it spent
defending or reacting. Store half-points (road is ½ CP for motorised units).

- Over CPA earns Disorganisation Points one for one (§6.21); −26 cohesion stops the unit (§6.26).
- Hard cap only for CPA ≤10: 150% in its own portion (§8.17).
- Attack 5, probe 2, barraged 3, defend 3, or 1 at −4 or worse (§11.22–11.27), charged to
  every unit in the hex.

**Who may keep moving (§8.23).** Only pieces that ended a movement segment within two
hexes of an enemy, plus released reserves (§18.25). A segment with no movement and no
combat ends the phase. No other limit on segments: CP, ammunition and cohesion bound it.

**Zones of control (CNA-57).** A hex exerts one with more than 1 stacking point and at
least 10 raw defensive assault points (§10.11, §10.15). Entering stops movement; no
ZOC-to-ZOC moves; break off 2 CP (contact) or 4 (engaged); friendly units negate it for
movement; held enemy hexes must be attacked or held off (§10.3).

**Reaction (CNA-68).** Triggered when an enemy unit moves adjacent. Eligibility per §8.53
and §8.54: motorised, not already in an enemy ZOC, not engaged, and not pinned by an
announced assault from a unit 6+ CPA faster. No break-off cost (§8.52).

**Reserves (CNA-69).** Status I or II on the piece. I moves one hex per segment and may
convert to II; release limits as §18.23–18.24.

## 3. Agent orders

A model is asked only when it has a real choice. A request with no legal option is skipped.

| Request | Who | Contents | When |
| --- | --- | --- | --- |
| Stage plan | A | organisation, reserves, supply, first movement | once per portion |
| Movement | A | ordered list of `{piece, to, via?}` | later segments |
| Reaction | B | which eligible pieces react, and where (§8.5) | an A unit moves adjacent |
| Guns and barrage | A and B, secretly | Forward or Back positions, barrage targets (§12) | segments with combat |
| Assault | B, then A | B: retreat before assault. Both, secretly: strength assignment, withheld points. A: attacks, probes | after barrage |
| Continue | A | another movement segment, or stop | after combat |

- Every choice is made when the rules give it, by the player who owns it. There are no
  standing orders and no engine defaults. A request with no legal option is skipped.
- Movement orders run in order. The batch stops and returns control whenever something
  happens that the player would have seen before choosing the next move: enemy contact, a
  refusal, or an enemy reaction.
- Orders address pieces. The engine handles the elements inside them.

Rough calls per side per stage: A makes 1 with no contact; with contact, each side makes about
2 per combat segment, plus 1 for B each time a reaction is possible.

**Prompt size.** A piece is one line with derived ratings; its own elements are listed
compactly. Enemy pieces show only what §3.62 allows (CNA-85).

## 4. Order of work

| Step | Work | Tickets |
| --- | --- | --- |
| 0 | Split `state.rs` and `rules.rs` by phase, no behaviour change | — |
| 1 | Element and scenario data, loader (counters still aggregated) | 99–103 |
| 2 | Requests, stage sequence, segments, CP accounting, initiative | 49, 50, 48 |
| 3 | Elements in the engine, stacking, attach/detach, shells | 56, 67, 66 |
| 4 | Zones of control and breaking off | 57 |
| 5 | Reaction and reserves | 68, 69 |
| 6 | Combat steps: barrage, anti-armour, retreat before assault, losses | 61, 60, 64, 63, 65 |
| 7 | Fog, observation, prompt | 85, 87, 95 |

**Parallel.** Step 1 alongside 0 and 2 (different files). A map lane (51–54) and scenario
data (84, 96) can run at any time after step 0. Steps 2 to 6 are sequential: each builds on
the last and edits the same code. Each step also updates the prompt, the web view and
`RULES-COVERAGE.md`, and keeps a mock player able to finish every scenario.

**Tests.** The rulebook's worked examples where it has them (§6.14, §6.21, §9.26, §15.25,
§15.51), one scripted stage per scenario, and a mock game per step.

## 5. Saved games and ratings

- Steps 2 to 6 each change what a recorded action means, so old records will not replay.
  `verify_records` already fails on both local records on `main`.
- Give records a `rules_epoch`. Bump it with each step. Ratings count only the current epoch.
- Mark every game unrated until step 7 is merged.
- Keep old record files. Show their results, not their replays.

## 6. Decisions

Each was settled by asking what happens in a real game.

1. **Non-phasing side:** prompted at every reaction, barrage and assault (§8.5, §8.6). No
   standing orders.
2. **Strength assignment:** the player assigns it every time (§8.6). No engine default.
3. **Old records:** show results only. A finished game is not replayed under new rules.
4. **Elements from the start.** Players log each unit's strength on TOE Log Sheets (§4.5),
   while the counter on the map stands for the formation (§19).
