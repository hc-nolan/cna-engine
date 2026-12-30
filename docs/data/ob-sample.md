# Operation Compass-era named-counter enumeration

> The engine reads `crates/engine/data/elements.tsv`, converted from this file. Correct ratings there;
> this file records the transcription and its sources.

Mechanics-only extraction from SPI's *The Campaign for North Africa*. This begins the full named land-counter roster; it is not a list of 1,800 combat units. See [ob-structure.md](ob-structure.md) for the physical-counter manifest and the OA/chart joins.

## Scope and reading the numbers

The scenario anchor is §60.23, the Italian Campaign, covering Game-Turns 1–20 and including Operation Compass; initial deployments are §§60.31 and 60.41: [scan n77](https://archive.org/download/campaign-for-north-africa/page/n77.jpg). The British/Commonwealth side is described here as the Western Desert Force / later Eighth Army side, not as an invented Eighth Army HQ counter. Tables cover the maneuver formations, named support/reserve units, Italian coastal/oasis garrisons and theater arrivals transcribed below. A theater arrival does not assert participation in a Compass battle. This is a concrete sample, not a complete scenario initialization: aircraft, SGSU, supply/transport markers, replacement points and all unrelated later formations are outside these tables.

- One row is one named counter. Historical `Regt` or `Brigade` in a battalion-sized unit name does not create additional counters. Parent is the OA assignment; attachments are recorded in the notes rather than duplicating a counter under two formations.
- `TOE` is the published arrival strength: numeric weapon-component counts or the numeric maximum when the OA prints `N`; `U@` strength is transcribed as its actual number. `—` is a printed not-applicable/unrated entry; `?` is unreadable or not supplied by the available source. A dash is not a zero.
- Offensive and defensive assault, barrage, anti-armor, AA and armor protection are **per TOE-point characteristics**, not a synthesized whole-counter combat strength. When a counter has several weapons, semicolon-separated numeric cells follow the **same component order** as the weapon column. No averaging is performed. Parentheses are the chart's restricted ratings, not uncertainty.
- `CPA profile` is the printed unit-ID allowance. `CPA weapon` is the separate weapon allowance; do not silently replace one with the other. The source describes assigned weapon CPA / lowest-component CPA and the fixed-CPA `*` exception (§4.46, [n9](https://archive.org/download/campaign-for-north-africa/page/n9.jpg)). `+` is the published motorization annotation. Fuel is the **weapon fuel-rate column**; it is not an initial fuel stock and is not a standalone infantry/HQ fuel demand. Missing nonweapon fuel is `?`.
- `Morale basic` and `Morale arrival` remain separate. `—` in arrival morale means no separate parenthesized arrival rating is printed, not morale zero. Group headers publish the common morale; individual overrides appear in their rows.
- `D` means initially deployed. Arrival fractions are `Operation Stage/Game-Turn` as printed in the OA chart, not calendar dates. Source disagreements are retained below.

The tables below begin the enumeration with **409 named counter rows**. No claim is made that all 409 are simultaneously on-map or that they are the complete 1,800-piece manifest.

## Source keys

| Information | Primary scan |
|---|---|
| OA reading and characteristic joins, §4.45–4.49 | [n9](https://archive.org/download/campaign-for-north-africa/page/n9.jpg) |
| Commonwealth unit-ID profiles, §4.46a | [n166](https://archive.org/download/campaign-for-north-africa/page/n166.jpg), [n167](https://archive.org/download/campaign-for-north-africa/page/n167.jpg) |
| Commonwealth tank/gun profiles, §4.47 | [n178](https://archive.org/download/campaign-for-north-africa/page/n178.jpg) (also chart-book copy n137) |
| Italian unit-ID profiles, §4.46b | [n168](https://archive.org/download/campaign-for-north-africa/page/n168.jpg), [n169](https://archive.org/download/campaign-for-north-africa/page/n169.jpg) |
| Italian tank/gun profiles, §4.48 | [n171](https://archive.org/download/campaign-for-north-africa/page/n171.jpg) |
| Commonwealth arrival/withdrawal schedule, §4.43a | [n113](https://archive.org/download/campaign-for-north-africa/page/n113.jpg) |
| Axis arrival schedule, §4.43b | [n144](https://archive.org/download/campaign-for-north-africa/page/n144.jpg) |
| Full OCR used to locate/cross-check pages | [Archive OCR](https://archive.org/download/campaign-for-north-africa/The%20Campaign%20for%20North%20Africa_djvu.txt) |

Images take precedence over OCR: e.g. the 7th Armored OA prints **6th RTR**, 7th Bde HQ with **1 A9**, and 8th Hussars with **7 A10**, not the OCR's displaced fragments.

## Commonwealth / Western Desert Force side

### 7th Armored Division

OA/counter identity source: [n116](https://archive.org/download/campaign-for-north-africa/page/n116.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 7th Armored Div HQ | HQ | — | b | D | 1 | 1 × Mark VI Light | 1 | 2 | 2 | — | 0 | 1 | 1 | +2 | — | 30* | 35 | 1 |
| 4th Armored Bde HQ | HQ | 7 Arm | b | D | 1 | 1 × Mark VI Light | 1 | 2 | 2 | — | 0 | 1 | 1 | +2 | — | 30* | 35 | 1 |
| 6th Royal Tank Regt | Tank | 4/7 | g | D | 10 | 10 × Mark VI Light | 10 | 2 | 2 | — | 0 | 1 | 1 | +2 | — | 25 | 35 | 1 |
| 7th Queens Own Hussars | Tank | 4/7 | g | D | 10 | 10 × Mark VI Light | 10 | 2 | 2 | — | 0 | 1 | 1 | +2 | — | 25 | 35 | 1 |
| 7th Armored Bde HQ | HQ | 7 Arm | d | D | 1 | 1 × A9 Cruiser | 1 | 3 | 3 | — | 3 | 1 | — | +2 | — | 20* | 25 | 2 |
| 1st Royal Tank Regt | Tank | 7/7 | g | D | 7 | 7 × A9 Cruiser | 10 | 3 | 3 | — | 3 | 1 | — | +2 | — | 25 | 25 | 2 |
| 8th Hussars | Tank | 7/7 | g | D | 7 | 7 × A10 Cruiser | 10 | 3 | 3 | — | 3 | 1 | 2 | +2 | — | 25 | 15 | 2 |
| 7th Support Group HQ | HQ | 7 Arm | a | D | — | — | — | — | — | — | — | — | — | +2 | — | 30 | — | ? |
| 1st KRRC | Infantry | 7 Spt | n | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +2 | — | 10+ | — | ? |
| 2nd Rifle Brigade | Infantry | 7 Spt | n | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +2 | — | 10+ | — | ? |
| 3rd Royal Horse Arty | Artillery | 7 Spt | aa | D | 6 | 6 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +2 | — | 15 | 15 | 1 |
| 4th Royal Horse Arty | Artillery | 7 Spt | x | D | 6 | 6 × 18/25-pounder Gun | 6 | 1 | 1 | 8 | 2 | — | — | +2 | — | 20 | 15 | 1 |
| 11th Hussars | Recce | 7 Spt | ll | D | 6 | — | 8 | 2 | 3 | — | — | — | 1 | +2 | — | 45 | — | ? |

### 4th Indian Division

OA/counter identity source: [n125](https://archive.org/download/campaign-for-north-africa/page/n125.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4th Indian Div HQ | HQ | — | a | D | — | — | — | — | — | — | — | — | — | +1 | 0 | 30 | — | ? |
| 5th Indian Bde HQ | HQ | 4 In | a | D | — | — | — | — | — | — | — | — | — | +1 | 0 | 30 | — | ? |
| 1st Royal Fusiliers | Infantry | 5 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 3/1 Punjab Regt | Infantry | 5 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 4/6 Rajputana Rifles | Infantry | 5 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 7th Indian Bde HQ | HQ | 4 In | a | 1/5 | — | — | — | — | — | — | — | — | — | +1 | 0 | 30 | — | ? |
| 1st Royal Sussex | Infantry | 7 In | p | 1/5 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 4/11 Sikhs | Infantry | 7 In | p | 1/5 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 4/16 Punjab Regt | Infantry | 7 In | p | 1/5 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 11th Indian Bde HQ | HQ | 4 In | a | D | — | — | — | — | — | — | — | — | — | +1 | 0 | 30 | — | ? |
| 2nd Camerons | Infantry | 11 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 1/6 Rajputana Rifles | Infantry | 11 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 4/7 Rajput Regt | Infantry | 11 In | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| Central India Horse | Recce | 4 In | ll | D | 8 | — | 8 | 2 | 3 | — | — | — | 1 | +1 | 0 | 45 | — | ? |
| 1st Field Artillery Regt | Artillery | 4 In | x | 3/3 | 6 | 6 × 18/25-pounder Gun | 6 | 1 | 1 | 8 | 2 | — | — | +1 | 0 | 20 | 15 | 1 |
| 25th Field Artillery Regt | Artillery | 4 In | x | D | 6 | 6 × 3.7-inch Howitzer | 6 | 0 | 0 | 7 | 0 | — | — | +1 | 0 | 20 | 15 | 1 |
| 31st Field Artillery Regt | Artillery | 4 In | x | D | 6 | 6 × 18-pounder Gun | 6 | 0 | 1 | 7 | (2) | — | — | +1 | 0 | 20 | 15 | 1 |

### 6th Australian Division

OA/counter identity source: [n123](https://archive.org/download/campaign-for-north-africa/page/n123.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 6th Australian Div HQ | HQ | — | a | D | — | — | — | — | — | — | — | — | — | +1 | −3 | 30 | — | ? |
| 16th Aus Infantry Bde HQ | HQ | 6 Aus | f | D | 1 | — | 1 | 0 | 1 | — | 2 | — | — | +1 | −3 | 20 | — | ? |
| 2/1 Aus Infantry Bn | Infantry | 16 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/2 Aus Infantry Bn | Infantry | 16 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/3 Aus Infantry Bn | Infantry | 16 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 17th Aus Infantry Bde HQ | HQ | 6 Aus | e | D | 1 | — | 1 | 0 | 1 | — | 1 | — | — | +1 | −3 | 20 | — | ? |
| 2/5 Aus Infantry Bn | Infantry | 17 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/6 Aus Infantry Bn | Infantry | 17 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/7 Aus Infantry Bn | Infantry | 17 Aus | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 19th Aus Infantry Bde HQ | HQ | 6 Aus | a | 2/9 | — | — | — | — | — | — | — | — | — | +1 | −3 | 30 | — | ? |
| 2/4 Aus Infantry Bn | Infantry | 19 Aus | p | 2/9 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/8 Aus Infantry Bn | Infantry | 19 Aus | p | 2/9 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 2/11 Aus Infantry Bn | Infantry | 19 Aus | p | 2/9 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | −3 | 10 | — | ? |
| 6th Aus Div Cavalry Regt | Recce | 6 Aus | ll | D | 8 | — | 8 | 2 | 3 | — | — | — | 1 | +1 | −3 | 45 | — | ? |
| 2/1 Aus Field Artillery Regt | Artillery | 6 Aus | x | 1/11 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | −3 | 20 | 15 | 1 |
| 2/2 Aus Field Artillery Regt | Artillery | 6 Aus | x | 1/7 | 3; 3 | 3 × 18-pounder Gun; 3 × 4.5-inch Howitzer | 6 | 0; 1 | 1; 0 | 7; 9 | (2); 0 | —; — | —; — | +1 | −3 | 20 | 15; 15 | 1; 1 |

### 2nd Armored Division (arrives during scenario)

OA/counter identity source: [n116](https://archive.org/download/campaign-for-north-africa/page/n116.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2nd Armored Div HQ | HQ | — | b | 1/15 | 1 | 1 × Mark VI Light | 1 | 2 | 2 | — | 0 | 1 | 1 | +2 | +1 | 30* | 35 | 1 |
| 1st Armored Bde HQ | HQ | 2 Arm | b | 1/15 | 1 | 1 × Mark VI Light | 1 | 2 | 2 | — | 0 | 1 | 1 | +2 | +1 | 30* | 35 | 1 |
| 4th Hussars | Tank | 1/2 | g | 1/15 | 5; 5 | 5 × A9 Cruiser; 5 × A10 Cruiser | 10 | 3; 3 | 3; 3 | —; — | 3; 3 | 1; 1 | —; 2 | +2 | +1 | 25 | 25; 15 | 2; 2 |
| 3rd Royal Tank Regt | Tank | 1/2 | g | 1/15 | 10 | 10 × Mark VI Light | 10 | 2 | 2 | — | 0 | 1 | 1 | +2 | +1 | 25 | 35 | 1 |
| 3rd Armored Bde HQ | HQ | 2 Arm | d | 1/15 | 1 | 1 × Crusader Mk. I | 1 | 3 | 4 | — | 3 | 1 | 3 | +2 | +1 | 20* | 25 | 3 |
| 5th Royal Tank Regt | Tank | 3/2 | g | 1/15 | 10 | 10 × A13 Cruiser | 10 | 2 | 3 | — | 3 | 0 | 2 | +2 | +1 | 25 | 30 | 2 |
| 2nd Support Group HQ | HQ | 2 Arm | a | 1/15 | — | — | — | — | — | — | — | — | — | +2 | +1 | 30 | — | ? |
| 1st Tower Hamlet Rifles | Infantry | 2 Spt | l | 1/15 | 6 | — | 6 | 2 | 2 | — | — | — | — | +2 | +1 | 10+ | — | ? |
| 1st Rangers | Infantry | 2 Spt | l | 1/15 | 6 | — | 6 | 2 | 2 | — | — | — | — | +2 | +1 | 10+ | — | ? |
| 2nd Royal Horse Arty | Artillery | 2 Spt | x | 1/15 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +2 | +1 | 20 | 15 | 1 |
| 102nd/NH Light AA/Anti-Tank Regt | Tank | 2 Spt | bb | 1/15 | 2; 2 | 2 × 2-pounder; 2 × Light AA (Bofors 40mm) | 6 | 1; (1) | 1; (1) | —; — | 4; (1) | —; 1 | —; — | +2 | +1 | 15 | 15; 15 | 1; 1 |
| Kings Dragoon Guards | Recce | 2 Spt | pp | 1/15 | 6 | — | 6 | 2 | 3 | — | — | — | 2 | +2 | +1 | 45 | — | ? |

### 2nd New Zealand Division (Egypt reserve; Compass-era arrivals only)

OA/counter identity source: [n128](https://archive.org/download/campaign-for-north-africa/page/n128.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2nd New Zealand Div HQ | HQ | — | a | D | — | — | — | — | — | — | — | — | — | +1 | — | 30 | — | ? |
| 4th New Zealand Bde HQ | HQ | 2 NZ | a | D | — | — | — | — | — | — | — | — | — | +1 | — | 30 | — | ? |
| 18th NZ Bn | Infantry | 4 NZ | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 19th NZ Bn | Infantry | 4 NZ | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 20th NZ Bn | Infantry | 4 NZ | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 6th New Zealand Bde HQ | HQ | 2 NZ | a | 3/6 | — | — | — | — | — | — | — | — | — | +1 | — | 30 | — | ? |
| 24th NZ Bn | Infantry | 6 NZ | m | 3/6 | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 25th NZ Bn | Infantry | 6 NZ | m | 3/6 | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 26th NZ Bn | Infantry | 6 NZ | m | 3/6 | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 27th New Zealand MG Bn | MG | 2 NZ | u | D | 2 | — | 3 | 4 | 6 | — | — | — | — | +1 | — | 8 | — | ? |
| 2nd New Zealand Cavalry | Recce | 2 NZ | ll | D | 8 | — | 8 | 2 | 3 | — | — | — | 1 | +1 | — | 45 | — | ? |
| 4th NZ Field Artillery Regt | Artillery | 2 NZ | x | D | 6 | 6 × 3.7-inch Howitzer | 6 | 0 | 0 | 7 | 0 | — | — | +1 | — | 20 | 15 | 1 |
| 6th NZ Field Artillery Regt | Artillery | 2 NZ | x | 3/2 | 6 | 6 × 18/25-pounder Gun | 6 | 1 | 1 | 8 | 2 | — | — | +1 | — | 20 | 15 | 1 |

### Polish (Carpathian) Brigade

OA/counter identity source: [n131](https://archive.org/download/campaign-for-north-africa/page/n131.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Polish Brigade HQ | HQ | — | a | 3/1 | — | — | — | — | — | — | — | — | — | +1 | −1 | 30 | — | ? |
| 1st Polish Bn | Infantry | Polish | s | 3/1 | 5 | — | 5 | 1 | 2 | — | — | — | — | +1 | −1 | 10 | — | ? |
| 2nd Polish Bn | Infantry | Polish | s | 3/1 | 5 | — | 5 | 1 | 2 | — | — | — | — | +1 | −1 | 10 | — | ? |
| 3rd Polish Bn | Infantry | Polish | s | 3/1 | 5 | — | 5 | 1 | 2 | — | — | — | — | +1 | −1 | 10 | — | ? |
| Kopanski MG Coy | MG | Polish | w | 3/1 | 1 | — | 2 | 4 | 6 | — | — | — | — | +1 | −1 | 8 | — | ? |
| 1st Polish Cavalry Regt | Recce | Polish | ss | 3/1 | 4 | — | 4 | 1 | 2 | — | — | — | 1 | +1 | −1 | 45 | — | ? |
| 1st Polish Anti-tank Coy | AT | Polish | dd | 3/1 | 1 | 1 × 2-pounder | 2 | 1 | 1 | — | 4 | — | — | +1 | −1 | 15 | 15 | 1 |
| 1st Polish Artillery Regt | Artillery | Polish | y | 3/1 | 4 | 4 × 18-pounder Gun | 4 | 0 | 1 | 7 | (2) | — | — | +1 | −1 | 20 | 15 | 1 |

### Independent armored battalions through GT20

OA/counter identity source: [n121](https://archive.org/download/campaign-for-north-africa/page/n121.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 3rd Kings Own Hussars | Tank | — | g | 3/4 | 10 | 10 × Mark VI Light | 10 | 2 | 2 | — | 0 | 1 | 1 | +1 | — | 25 | 35 | 1 |
| 2nd Royal Tank Regt | Tank | — | g | 3/2 | 10 | 10 × A13 Cruiser | 10 | 2 | 3 | — | 3 | 0 | 2 | +1 | — | 25 | 30 | 2 |
| 7th Royal Tank Regt | Tank | — | g | 3/2 | 10 | 10 × Matilda Mk. II | 10 | 3 | 4 | — | 3 | 0 | 6 | +1 | — | 25 | 15 | 3 |

### Independent British infantry through GT20

OA/counter identity source: [n121](https://archive.org/download/campaign-for-north-africa/page/n121.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1st Buffs | Infantry | — | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 3rd Coldstream Guards | Infantry | — | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Hampshire | Infantry | — | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2nd Kings Own Royal Regt | Infantry | — | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st South Staffordshires | Infantry | — | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2nd Scots Guards | Infantry | — | p | D | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Cheshire MG Bn | MG | — | u | D | 3 | — | 3 | 4 | 6 | — | — | — | — | +1 | — | 8 | — | ? |
| 1st RNF MG Bn | MG | — | u | D | 3 | — | 3 | 4 | 6 | — | — | — | — | +1 | — | 8 | — | ? |
| A Bn, Special Service Bde | Infantry | — | h | 2/19 | 5 | — | 5 | 2 | 2 | — | — | — | — | +1 | — | 15 | — | ? |

### 70th Division battalions/brigade present before its HQ arrives

OA/counter identity source: [n119](https://archive.org/download/campaign-for-north-africa/page/n119.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 16th Infantry Bde HQ | HQ | — | c | D | 3 | 3 × 3.7-inch Howitzer | 3 | 0 | 0 | 7 | 0 | — | — | +1 | — | 30 | 15 | 1 |
| 2nd Queens Royal Regt | Infantry | 16 | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2nd Leicesters | Infantry | 16 | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Argyll & Sutherland | Infantry | 16 | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Essex | Infantry | — | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Durham Light Infantry | Infantry | — | m | D | 6 | — | 6 | 2 | 2 | — | — | — | — | +1 | — | 10 | — | ? |

### Independent Commonwealth artillery through GT20

OA/counter identity source: [n122](https://archive.org/download/campaign-for-north-africa/page/n122.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 8th Field Artillery Regt | Artillery | — | x | D | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | — | 20 | 15 | 1 |
| 51st Field Artillery Regt | Artillery | — | x | 1/15 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | — | 20 | 15 | 1 |
| 7th Medium Artillery Regt | Artillery | — | x | D | 6 | 6 × 60-pounder Gun | 6 | 1 | 0 | 12 | 1 | — | — | +1 | — | 20 | 15 | 1 |
| 8th Medium Artillery Regt | Artillery | — | x | D | 1; 3 | 1 × 6-inch Howitzer; 3 × 60-pounder Gun | 6 | 1; 1 | 0; 0 | 15; 12 | 1; 1 | —; — | —; — | +1 | — | 20 | 15; 15 | 1; 1 |
| 64th Medium Artillery Regt | Artillery | — | x | 1/16 | 6 | 6 × 4.5-inch Gun | 6 | 1 | 0 | 11 | 1 | — | — | +1 | — | 20 | 15 | 1 |
| 1st Royal Horse Arty Regt | Artillery | — | x | 1/15 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | — | 20 | 15 | 1 |
| 104th Royal Horse Arty Regt | Artillery | — | x | 2/15 | 4 | 4 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | — | 20 | 15 | 1 |
| 107th Royal Horse Arty Regt | Artillery | — | x | 3/9 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | — | 20 | 15 | 1 |

### Independent Commonwealth anti-tank through GT20

OA/counter identity source: [n120](https://archive.org/download/campaign-for-north-africa/page/n120.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 65th Anti-tank Regt | AT | — | aa | D | 6 | 6 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +1 | — | 15 | 15 | 1 |
| 149th Anti-tank Regt | AT | — | aa | D | 8 | 8 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +1 | — | 15 | 15 | 1 |
| 106th Royal Horse Arty Regt | AT | — | aa | 1/11 | 8 | 8 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +1 | — | 15 | 15 | 1 |

### Independent Commonwealth anti-air through GT20

OA/counter identity source: [n123](https://archive.org/download/campaign-for-north-africa/page/n123.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 13th Light AA Regt | AA | — | ee | 2/11 | 6 | 6 × Light AA (Bofors 40mm) | 6 | (1) | (1) | — | (1) | 1 | — | +1 | — | 15 | 15 | 1 |
| 15th Light AA Regt | AA | — | ee | D | 6 | 6 × Light AA (Bofors 40mm) | 6 | (1) | (1) | — | (1) | 1 | — | +1 | — | 15 | 15 | 1 |
| 52nd Light AA Regt | AA | — | ee | 3/12 | 6 | 6 × Light AA (Bofors 40mm) | 6 | (1) | (1) | — | (1) | 1 | — | +1 | — | 15 | 15 | 1 |
| 57th Light AA Regt | AA | — | ee | D | 6 | 6 × Light AA (Bofors 40mm) | 6 | (1) | (1) | — | (1) | 1 | — | +1 | — | 15 | 15 | 1 |
| 2nd Heavy AA Regt | AA | — | gg | 1/15 | 2 | 2 × Heavy AA (3.7-inch) | 2 | (1) | (1) | — | (7) | 4 | — | +1 | — | 15 | 15 | 1 |
| 9th Heavy AA Regt | AA | — | gg | D | 2 | 2 × Heavy AA (3.7-inch) | 2 | (1) | (1) | — | (7) | 4 | — | +1 | — | 15 | 15 | 1 |
| 74th Heavy AA Regt | AA | — | gg | 3/12 | 2 | 2 × Heavy AA (3.7-inch) | 2 | (1) | (1) | — | (7) | 4 | — | +1 | — | 15 | 15 | 1 |

### Other Commonwealth HQ and foreign units

OA/counter identity source: [n120](https://archive.org/download/campaign-for-north-africa/page/n120.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Matruh Garrison / Selby Force HQ | HQ | — | a | D | — | — | — | — | — | — | — | — | — | ? | — | 30 | — | ? |

### Foreign independent units

OA/counter identity source: [n131](https://archive.org/download/campaign-for-north-africa/page/n131.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 11th Czech Bn | Infantry | — | s | 3/8 | 5 | — | 5 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 1st Company, French Motor Marine | Infantry company | — | v | 3/65 [OA]; D [scenario] | 1 | — | 1 | 1 | 1 | — | — | — | — | +1 | — | 10+ | — | ? |

### 9th Australian Division — only formations arriving by GT20

OA/counter identity source: [n124](https://archive.org/download/campaign-for-north-africa/page/n124.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 9th Australian Div HQ | HQ | — | a | 3/20 | — | — | — | — | — | — | — | — | — | +1 | — | 30 | — | ? |
| 20th Australian Infantry Bde HQ | HQ | 9 Aus | f | 1/13 | 1 | — | 1 | 0 | 1 | — | 2 | — | — | +1 | 0 | 20 | — | ? |
| 2/13 Aus Infantry Bn | Infantry | 20 Aus | p | 1/13 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 2/15 Aus Infantry Bn | Infantry | 20 Aus | p | 1/13 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 2/17 Aus Infantry Bn | Infantry | 20 Aus | p | 1/13 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 26th Australian Infantry Bde HQ | HQ | 9 Aus | f | 3/20 | 1 | — | 1 | 0 | 1 | — | 2 | — | — | +1 | — | 20 | — | ? |
| 2/23 Aus Infantry Bn | Infantry | 26 Aus | p | 3/20 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2/24 Aus Infantry Bn | Infantry | 26 Aus | p | 3/20 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2/48 Aus Infantry Bn | Infantry | 26 Aus | p | 3/20 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | — | 10 | — | ? |
| 2/3 Aus Anti-tank Regt | AT | 9 Aus | aa | 3/20 | 8 | 8 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +1 | — | 15 | 15 | 1 |

### 18th Australian Brigade (7th Australian Division units represented separately)

OA/counter identity source: [n124](https://archive.org/download/campaign-for-north-africa/page/n124.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 18th Aus Infantry Bde HQ | HQ | — | f | 3/14 | 1 | — | 1 | 0 | 1 | — | 2 | — | — | +1 | 0 | 20 | — | ? |
| 2/9 Aus Infantry Bn | Infantry | 18 Aus | p | 3/14 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 2/10 Aus Infantry Bn | Infantry | 18 Aus | p | 3/14 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 2/12 Aus Infantry Bn | Infantry | 18 Aus | p | 3/14 | 6 | — | 6 | 1 | 2 | — | — | — | — | +1 | 0 | 10 | — | ? |
| 7th Aus Div Cavalry Regt | Recce | 18 Aus | ll | 3/14 | 8 | — | 8 | 2 | 3 | — | — | — | 1 | +1 | 0 | 45 | — | ? |
| 2/1 Aus MG Bn | MG | 18 Aus | u | 3/14 | 3 | — | 3 | 4 | 6 | — | — | — | — | +1 | 0 | 8 | — | ? |
| 2/1 Aus Anti-tank Regt | AT | 18 Aus | aa | 3/14 | 8 | 8 × 2-pounder | 8 | 1 | 1 | — | 4 | — | — | +1 | 0 | 15 | 15 | 1 |
| 2/3 Aus Field Artillery Regt | Artillery | 18 Aus | x | 3/14 | 6 | 6 × 25-pounder Gun | 6 | 1 | 1 | 8 | 5 | — | — | +1 | 0 | 20 | 15 | 1 |

### 22nd Guards Brigade — disputed arrival

Source: [n120](https://archive.org/download/campaign-for-north-africa/page/n120.jpg), [n113](https://archive.org/download/campaign-for-north-africa/page/n113.jpg).

| Unit | Type | ID | Arrives (schedule; OA) | TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale | CPA | Fuel |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 22nd Guards Bde HQ | HQ | a | 3/20; 3/21 | — | — | — | — | — | — | — | ? | 30 | ? |

### Unassigned Indian-colored British unit present initially

Source: [n126](https://archive.org/download/campaign-for-north-africa/page/n126.jpg); infantry profile [n166](https://archive.org/download/campaign-for-north-africa/page/n166.jpg).

| Unit | Type | ID | Arrives | TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | CPA | Fuel |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1st Welch Regt | Infantry | m | D | 6 | 2 | 2 | — | — | — | — | +1 | 10 | ? |

## Italian side / Tenth Army-era forces

### 1st Libyan Infantry Division (Sibille)

OA/counter identity source: [n147](https://archive.org/download/campaign-for-north-africa/page/n147.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 Libyan Infantry HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 30 | — | ? |
| 1 Libyan Regt HQ | HQ | 1 Libyan | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −2 | — | 20* | 15 | 1 |
| VIII Libyan Bn | Infantry | 1 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| IX Libyan Bn | Infantry | 1 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| X Libyan Bn | Infantry | 1 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 2 Libyan Regt HQ | HQ | 1 Libyan | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −2 | — | 20* | 15 | 1 |
| XI Libyan Bn | Infantry | 2 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XII Libyan Bn | Infantry | 2 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XIII Libyan Bn | Infantry | 2 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 1 Libyan Artillery Regt | Artillery | 1 Libyan | jj | D | 6 | 6 × 75/27 Gun (pre-GT63) | 12 | 1 | 1 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 1st Libyan Anti-tank Coy | AT | 1 Libyan | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −2 | — | 15 | 15 | 1 |

### 2nd Libyan Infantry Division (Pescatori)

OA/counter identity source: [n147](https://archive.org/download/campaign-for-north-africa/page/n147.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2 Libyan Infantry HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 30 | — | ? |
| 3 Libyan Regt HQ | HQ | 2 Libyan | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −2 | — | 20* | 15 | 1 |
| II Libyan Bn | Infantry | 3 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| VI Libyan Bn | Infantry | 3 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| VII Libyan Bn | Infantry | 3 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 4 Libyan Regt HQ | HQ | 2 Libyan | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −2 | — | 20* | 15 | 1 |
| XIV Libyan Bn | Infantry | 4 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XV Libyan Bn | Infantry | 4 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XVI Libyan Bn | Infantry | 4 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 2 Libyan Artillery Regt | Artillery | 2 Libyan | jj | D | 9; 3 | 9 × 75/27 Gun (pre-GT63); 3 × 100/17 Howitzer | 12 | 1; 1 | 1; 0 | 6; 8 | 0; 0 | —; — | —; — | −2 | — | 15 | 15; 15 | 1; 1 |

### Gruppo Maletti

OA/counter identity source: [n149](https://archive.org/download/campaign-for-north-africa/page/n149.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Maletti Div HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 30 | — | ? |
| I Libyan Mtr Regt HQ | HQ | Maletti | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 20 | — | ? |
| I Libyan Mtr Bn | Infantry | I Libyan Mtr | w | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10+ | — | ? |
| III Libyan Mtr Bn | Infantry | I Libyan Mtr | w | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10+ | — | ? |
| V Libyan Mtr Bn | Infantry | I Libyan Mtr | w | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10+ | — | ? |
| 5th Libyan Regt HQ | HQ | Maletti | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 20 | — | ? |
| XVII Libyan Bn | Infantry | 5 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XIX Libyan Bn | Infantry | 5 Libyan | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| Sahariano Camel Regt HQ | HQ | Maletti | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 20 | — | ? |
| 1 Sahariano Camel Bn | Camel | Sahariano | zz | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 2 Sahariano Camel Bn | Camel | Sahariano | zz | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 3 Sahariano Camel Bn | Camel | Sahariano | zz | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 1st Maletti Artillery Bn | Artillery | Maletti | mm | D | 3 | 3 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 2nd Maletti Artillery Bn | Artillery | Maletti | mm | D | 2 | 2 × 75/18 Gun-Howitzer | 4 | 1 | 0 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |

### Libyan Tank Command (Babini Gruppo Corazzato)

OA/counter identity source: [n148](https://archive.org/download/campaign-for-north-africa/page/n148.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Libyan Tank Command HQ | HQ | — | d | D | 1 | 1 × M11/39 | 1 | 3 | 3 | — | 2 | 1 | 2 | 0 | — | 30* | 20 | 2 |
| Aresca (1st) Regt HQ | HQ | LTC | d | D | 1 | 1 × CV33 (L3/35) | 1 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30* | 25 | 1 |
| XXI(L) Tank Bn | Tank | Aresca (1st) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| LXII(L) Tank Bn | Tank | Aresca (1st) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| LXIII(L) Tank Bn | Tank | Aresca (1st) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| I(M) Tank Bn | Tank | Aresca (1st) | l | D | 7 | 7 × M11/39 | 7 | 3 | 3 | — | 2 | 1 | 2 | 0 | — | 30 | 20 | 2 |
| Trivioli (2nd) Regt HQ | HQ | LTC | d | D | 1 | 1 × CV33 (L3/35) | 1 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30* | 25 | 1 |
| IX(L) Tank Bn | Tank | Trivioli (2nd) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| XX(L) Tank Bn | Tank | Trivioli (2nd) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| LX(L) Tank Bn | Tank | Trivioli (2nd) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| LXI(L) Tank Bn | Tank | Trivioli (2nd) | k | D | 9 | 9 × CV33 (L3/35) | 9 | 1 | 2 | — | 0 | 0 | 1 | 0 | — | 30 | 25 | 1 |
| II(M) Tank Bn | Tank | Trivioli (2nd) | l | D | 7 | 7 × M11/39 | 7 | 3 | 3 | — | 2 | 1 | 2 | 0 | — | 30 | 20 | 2 |

### 60th Sabratha Division

OA/counter identity source: [n148](https://archive.org/download/campaign-for-north-africa/page/n148.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 60th Div HQ | HQ | — | b | 1/12 | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 30 | — | ? |
| 85 Infantry Regt HQ | HQ | 60 | h | 1/12 | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/85 Infantry Bn | Infantry | 85 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/85 Infantry Bn | Infantry | 85 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/85 Infantry Bn | Infantry | 85 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 86 Infantry Regt HQ | HQ | 60 | h | 1/12 | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/86 Infantry Bn | Infantry | 86 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/86 Infantry Bn | Infantry | 86 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/86 Infantry Bn | Infantry | 86 | u | 1/12 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 60th Machinegun Bn | MG | 60 | bb | 1/12 | 2 | — | 2 | 5 | 7 | — | — | — | — | −1 | — | 8 | — | ? |
| 60th Anti-tank Coy | AT | 60 | rr | 1/12 | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −1 | — | 15 | 15 | 1 |
| 42 Artillery Regt | Artillery | 60 | kk | 1/12 | 6; 3; 3 | 6 × 75/27 Gun (pre-GT63); 3 × 100/17 Howitzer; 3 × Heavy AA (75/46 Mod. 34) | 9+3 | 1; 1; (1) | 1; 0; (1) | 6; 8; — | 0; 0; (5) | —; —; 2 | —; —; — | −1 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 60th Engineer Bn | Engineer | 60 | bbb | 1/12 | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 25 | — | ? |
| 60th Bersaglieri Mitrg Coy | Recce | 60 | aaa | 1/12 | 1 | — | 1 | 4 | 3 | — | — | — | — | −1 | — | 25 | — | ? |

### 64th Catanzaro Division

OA/counter identity source: [n152](https://archive.org/download/campaign-for-north-africa/page/n152.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 64th Div HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 30 | — | ? |
| 141 Infantry Regt HQ | HQ | 64 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/141 Infantry Bn | Infantry | 141 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/141 Infantry Bn | Infantry | 141 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/141 Infantry Bn | Infantry | 141 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 142 Infantry Regt HQ | HQ | 64 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/142 Infantry Bn | Infantry | 142 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/142 Infantry Bn | Infantry | 142 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/142 Infantry Bn | Infantry | 142 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 64th Machinegun Bn | MG | 64 | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | −1 | — | 8 | — | ? |
| 64th Anti-tank Coy | AT | 64 | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −1 | — | 15 | 15 | 1 |
| 203 Artillery Regt | Artillery | 64 | kk | D | 6; 3; 3 | 6 × 75/18 Gun-Howitzer; 3 × 105/28 Gun; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; (1) | 0; 1; (1) | 6; 9; — | 0; 1; 2 | —; —; 1 | —; —; — | −1 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 64th Engineer Bn | Engineer | 64 | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 25 | — | ? |

### 1 CCNN Division

OA/counter identity source: [n159](https://archive.org/download/campaign-for-north-africa/page/n159.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 CCNN Div HQ | HQ | — | g | D | 1 | — | 1 | — | — | — | — | — | — | 0 | — | 20 | — | ? |
| 219 Legion HQ | HQ | 1 CCNN | g | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20 | 15 | 1 |
| 129 Infantry Bn | Infantry | 219 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 133 Infantry Bn | Infantry | 219 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 146 Infantry Bn | Infantry | 219 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 233 Legion HQ | HQ | 1 CCNN | g | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20 | 15 | 1 |
| 114 Infantry Bn | Infantry | 233 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 116 Infantry Bn | Infantry | 233 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 118 Infantry Bn | Infantry | 233 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 201 Machinegun Bn | MG | 1 CCNN | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | 0 | — | 8 | — | ? |
| 201 Artillery Regt | Artillery | 1 CCNN | kk | D | 6; 3; 2 | 6 × 75/27 Gun (pre-GT63); 3 × 100/17 Howitzer; 2 × Heavy AA (75/46 Mod. 34) | 9+3 | 1; 1; (1) | 1; 0; (1) | 6; 8; — | 0; 0; (5) | —; —; 2 | —; —; — | 0 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 201 Engineer Bn | Engineer | 1 CCNN | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | 0 | — | 25 | — | ? |
| 201 Bersaglieri Mitrg Coy | Recce | 1 CCNN | aaa | D | 1 | — | 1 | 4 | 3 | — | — | — | — | 0 | — | 25 | — | ? |

### 2 CCNN Division

OA/counter identity source: [n158](https://archive.org/download/campaign-for-north-africa/page/n158.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2 CCNN Div HQ | HQ | — | g | D | 1 | — | 1 | — | — | — | — | — | — | 0 | — | 20 | — | ? |
| 238 Legion HQ | HQ | 2 CCNN | g | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20 | 15 | 1 |
| 138 Infantry Bn | Infantry | 238 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 140 Infantry Bn | Infantry | 238 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 145 Infantry Bn | Infantry | 238 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 231 Legion HQ | HQ | 2 CCNN | g | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20 | 15 | 1 |
| 131 Infantry Bn | Infantry | 231 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 132 Infantry Bn | Infantry | 231 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 135 Infantry Bn | Infantry | 231 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 202 Machinegun Bn | MG | 2 CCNN | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | 0 | — | 8 | — | ? |
| 202 Artillery Regt | Artillery | 2 CCNN | kk | D | 3; 6; 2 | 3 × 75/18 Gun-Howitzer; 6 × 100/17 Howitzer; 2 × Heavy AA (75/46 Mod. 34) | 9+3 | 1; 1; (1) | 0; 0; (1) | 6; 8; — | 0; 0; (5) | —; —; 2 | —; —; — | 0 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 202 Engineer Bn | Engineer | 2 CCNN | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | 0 | — | 25 | — | ? |
| 202 Bersaglieri Mitrg Coy | Recce | 2 CCNN | aaa | D | 1 | — | 1 | 4 | 3 | — | — | — | — | 0 | — | 25 | — | ? |

### 4 CCNN Division

OA/counter identity source: [n160](https://archive.org/download/campaign-for-north-africa/page/n160.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 CCNN Div HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | 0 | — | 30 | — | ? |
| 240 Legion HQ | HQ | 4 CCNN | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20* | 15 | 1 |
| 70 Infantry Bn | Infantry | 240 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 119 Infantry Bn | Infantry | 240 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 176 Infantry Bn | Infantry | 240 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 270 Legion HQ | HQ | 4 CCNN | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | 0 | — | 20* | 15 | 1 |
| 3 Infantry Bn | Infantry | 270 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 17 Infantry Bn | Infantry | 270 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 170 Infantry Bn | Infantry | 270 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 204 Machinegun Bn | MG | 4 CCNN | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | 0 | — | 8 | — | ? |
| 204 Artillery Regt | Artillery | 4 CCNN | kk | D | 6; 3; 2 | 6 × 75/18 Gun-Howitzer; 3 × 105/28 Gun; 2 × Heavy AA (75/46 Mod. 34) | 9+3 | 1; 1; (1) | 0; 1; (1) | 6; 9; — | 0; 1; (5) | —; —; 2 | —; —; — | 0 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 204 Engineer Bn | Engineer | 4 CCNN | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | 0 | — | 25 | — | ? |

### 3 CCNN Division dispersed elements (no divisional HQ counter)

OA/counter identity source: [n159](https://archive.org/download/campaign-for-north-africa/page/n159.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 250 Legion HQ | HQ | — | g | D | 1 | — | 1 | — | — | — | — | — | — | −2 | — | 20 | — | ? |
| 81 Infantry Bn | Infantry | 250 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 156 Infantry Bn | Infantry | 250 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 158 Infantry Bn | Infantry | 250 | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 203 Machinegun Bn | MG | — | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | −2 | — | 8 | — | ? |
| 214 Artillery Regt | Artillery | — | kk | D | 6; 3 | 6 × 75/18 Gun-Howitzer; 3 × 100/17 Howitzer | 9+3 | 1; 1 | 0; 0 | 6; 8 | 0; 0 | —; — | —; — | −2 | — | 15 | 15; 15 | 1; 1 |
| 203 Engineer Bn | Engineer | — | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 25 | — | ? |

### 61st Sirte Division

Source: page 4 of SPI's [September 1979 errata](https://www.spigames.net/db_pages/ERR_CampaignforNorthAfrica.pdf), which supplies this sheet; ratings from [n171](https://archive.org/download/campaign-for-north-africa/page/n171.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 61 Sirte Div HQ | HQ | — | b | 3/10 | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 30 | — | ? |
| 69 Infantry Regt HQ | HQ | 61 | h | 3/10 | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/69 Infantry Bn | Infantry | 69 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/69 Infantry Bn | Infantry | 69 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/69 Infantry Bn | Infantry | 69 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 70 Infantry Regt HQ | HQ | 61 | h | 3/10 | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/70 Infantry Bn | Infantry | 70 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/70 Infantry Bn | Infantry | 70 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/70 Infantry Bn | Infantry | 70 | u | 3/10 | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 61 Machinegun Bn | MG | 61 | bb | 3/10 | 2 | — | 2 | 5 | 7 | — | — | — | — | −1 | — | 8 | — | ? |
| 61 Anti-tank Coy | AT | 61 | rr | 3/10 | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −1 | — | 15 | 15 | 1 |
| 43 Artillery Regt | Artillery | 61 | kk | 3/10 | 6; 3; 6 | 6 × 75/27 Gun (pre-GT63); 3 × 100/17 Howitzer; 6 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; (1) | 1; 0; (1) | 6; 8; — | 0; 0; 2 | —; —; 1 | —; —; — | −1 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 61 Engineer Bn | Engineer | 61 | bbb | 3/10 | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 25 | — | ? |
| 61 Brs | Recce | 61 | aaa | 3/10 | 1 | — | 1 | 4 | 3 | — | — | — | — | −1 | — | 25 | — | ? |

### 62nd Marmarica Division

Source: page 4 of SPI's [September 1979 errata](https://www.spigames.net/db_pages/ERR_CampaignforNorthAfrica.pdf), which supplies this sheet; ratings from [n171](https://archive.org/download/campaign-for-north-africa/page/n171.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 62 Marmarica Div HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 30 | — | ? |
| 115 Infantry Regt HQ | HQ | 62 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/115 Infantry Bn | Infantry | 115 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/115 Infantry Bn | Infantry | 115 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/115 Infantry Bn | Infantry | 115 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 116 Infantry Regt HQ | HQ | 62 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/116 Infantry Bn | Infantry | 116 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/116 Infantry Bn | Infantry | 116 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/116 Infantry Bn | Infantry | 116 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 62 Machinegun Bn | MG | 62 | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | −1 | — | 8 | — | ? |
| 62 Anti-tank Coy | AT | 62 | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −1 | — | 15 | 15 | 1 |
| 44 Artillery Regt | Artillery | 62 | kk | D | 6; 3; 3 | 6 × 75/27 Gun (pre-GT63); 3 × 105/28 Gun; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; (1) | 1; 1; (1) | 6; 9; — | 0; 1; 2 | —; —; 1 | —; —; — | −1 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 62 Engineer Bn | Engineer | 62 | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 25 | — | ? |

### 63rd Cirene Division

Source: page 4 of SPI's [September 1979 errata](https://www.spigames.net/db_pages/ERR_CampaignforNorthAfrica.pdf), which supplies this sheet; ratings from [n171](https://archive.org/download/campaign-for-north-africa/page/n171.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 63 Cirene Div HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 30 | — | ? |
| 157 Infantry Regt HQ | HQ | 63 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/157 Infantry Bn | Infantry | 157 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/157 Infantry Bn | Infantry | 157 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/157 Infantry Bn | Infantry | 157 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 158 Infantry Regt HQ | HQ | 63 | h | D | 1 | 1 × 65/17 Gun | 1 | 1 | 1 | 5 | 0 | — | — | −1 | — | 20* | 15 | 1 |
| I/158 Infantry Bn | Infantry | 158 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| II/158 Infantry Bn | Infantry | 158 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| III/158 Infantry Bn | Infantry | 158 | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |
| 63 Machinegun Bn | MG | 63 | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | −1 | — | 8 | — | ? |
| 63 Anti-tank Coy | AT | 63 | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −1 | — | 15 | 15 | 1 |
| 45 Artillery Regt | Artillery | 63 | kk | D | 6; 3; 3 | 6 × 75/18 Gun-Howitzer; 3 × 100/17 Howitzer; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; (1) | 0; 0; (1) | 6; 8; — | 0; 0; 2 | —; —; 1 | —; —; — | −1 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| 63 Engineer Bn | Engineer | 63 | bbb | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −1 | — | 25 | — | ? |
| 63 Brs | Recce | 63 | aaa | D | 1 | — | 1 | 4 | 3 | — | — | — | — | −1 | — | 25 | — | ? |

### Compass-era independent Italian infantry/recce

OA/counter identity source: [n157](https://archive.org/download/campaign-for-north-africa/page/n157.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| XVIII Libyan Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XXXII Libyan Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XXXIII Libyan Bn | Infantry | — | x | 2/10 | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XXXIV Libyan Bn | Infantry | — | x | 2/12 | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| XXXV Libyan Bn | Infantry | — | x | 2/15 | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| II/87 Fanterie Bn | Infantry | — | u | 2/15 | 7 | — | 7 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| 10th Bersaglieri Regt HQ | HQ | — | c | 1/11 | (1) | — | (1) | (3) | (2) | — | (1) | — | (1) | +1 | — | 30* | — | ? |
| 16th Bersaglieri Mtr Bn | Infantry | — | t | 1/11 | 7 | — | 7 | 3 | 2 | — | 1 | — | 1 | +1 | — | 10+ | — | ? |
| 34th Bersaglieri Mtr Bn | Infantry | — | t | 1/11 | 7 | — | 7 | 3 | 2 | — | 1 | — | 1 | +1 | — | 10+ | — | ? |
| 35th Bersaglieri Mtr Bn | Infantry | — | t | 1/11 | 7 | — | 7 | 3 | 2 | — | 1 | — | 1 | +1 | — | 10+ | — | ? |
| 22nd Bersaglieri Mitrg Coy | Infantry | — | aaa | 1/10 | 1 | — | 1 | 4 | 3 | — | — | — | — | +1 | — | 25 | — | ? |
| Libyan Parachute Regt HQ | HQ | — | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −2 | — | 20 | — | ? |
| 1st Libyan Parachute Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 1st Carabinieri Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −2 | — | 10 | — | ? |
| 4th Fanterie Mtr Regt (4/10 Army) | Infantry | — | m | D | 10 | — | 10 | 1 | 1 | — | — | — | — | −1 | — | 10 | — | ? |

### Independent Italian tanks arriving through GT20

OA/counter identity source: [n156](https://archive.org/download/campaign-for-north-africa/page/n156.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| I(L) Tank Bn | Tank | — | ? | 1/18 | 4 | 4 × CV33 (L3/35) | ? | 1 | 2 | — | 0 | 0 | 1 | 0 | — | ? | 25 | 1 |
| II(L) Tank Bn | Tank | — | ? | 1/18 | 4 | 4 × CV33 (L3/35) | ? | 1 | 2 | — | 0 | 0 | 1 | 0 | — | ? | 25 | 1 |
| V(M) Tank Bn | Tank | — | ? | 3/13 | 7 | 7 × M13/40 | ? | 3 | 3 | — | 3 | 1 | 3 | 0 | — | ? | 20 | 2 |
| XXI(M) Tank Bn | Tank | — | ? | 3/17 | 7 | 7 × M13/40 | ? | 3 | 3 | — | 3 | 1 | 3 | 0 | — | ? | 20 | 2 |

### 132nd Ariete Division (theater arrival 1/18; not a Compass engagement claim)

OA/counter identity source: [n146](https://archive.org/download/campaign-for-north-africa/page/n146.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ariete (132nd) Div HQ | HQ | — | d | 1/18 | 1 | 1 × M13/40 | 1 | 3 | 3 | — | 3 | 1 | 3 | +1 | — | 30* | 20 | 2 |
| 132 Regt Corazzata HQ | HQ | Ariete | d | 1/18 | 1 | 1 × M13/40 | 1 | 3 | 3 | — | 3 | 1 | 3 | +1 | — | 30* | 20 | 2 |
| VII(M) Tank Bn | Tank | 132 RC | l | 1/18 | 7 | 7 × M13/40 | 7 | 3 | 3 | — | 3 | 1 | 3 | +1 | — | 30 | 20 | 2 |
| VIII(M) Tank Bn | Tank | 132 RC | l | 1/18 | 7 | 7 × M13/40 | 7 | 3 | 3 | — | 3 | 1 | 3 | +1 | — | 30 | 20 | 2 |
| IX(M) Tank Bn | Tank | 132 RC | l | 1/18 | 7 | 7 × M13/40 | 7 | 3 | 3 | — | 3 | 1 | 3 | +1 | — | 30 | 20 | 2 |
| 8th Bersaglieri Regt HQ | HQ | Ariete | c | 1/18 | (1) | — | (1) | (3) | (2) | — | (1) | — | (1) | +1 | — | 30* | — | ? |
| 3th Bersaglieri Mitrg Bn | Infantry | 8 Brs | n | 1/18 | 6 | — | 6 | 4 | 3 | — | — | — | — | +1 | — | 25 | — | ? |
| 5th Bersaglieri Mitrg Bn | Infantry | 8 Brs | t | 1/18 | 7 | — | 7 | 3 | 2 | — | 1 | — | 1 | +1 | — | 10+ | — | ? |
| 12th Bersaglieri Mitrg Bn | Infantry | 8 Brs | t | 1/18 | 7 | — | 7 | 3 | 2 | — | 1 | — | 1 | +1 | — | 10+ | — | ? |
| 2nd Anti-tank Bn | AT | Ariete | qq | 1/18 | 6 | 6 × 47/32 Mod. 37 | 6 | 1 | 1 | — | 4 | — | — | +1 | — | 15 | 15 | 1 |
| RECo Nizza Cavalleria | Recce | Ariete | ww | 1/18 | 6 | — | 6 | 3 | 2 | — | — | — | 1 | +1 | — | 45 | — | ? |
| 132nd Artillery Regt | Artillery | Ariete | kk | 1/18 | 3; 3; 3; 6 | 3 × 75/27 Gun (pre-GT63); 3 × 75/18 Gun-Howitzer; 3 × 105/28 Gun; 6 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; 1; (1) | 1; 0; 1; (1) | 6; 6; 9; — | 0; 0; 1; 2 | —; —; —; 1 | —; —; —; — | +1 | — | 15 | 15; 15; 15; 15 | 1; 1; 1; 1 |

### Saharan Detachment

OA/counter identity source: [n153](https://archive.org/download/campaign-for-north-africa/page/n153.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Saharan Detachment HQ | HQ | — | b | D | (1) | — | (1) | 0 | (1) | — | — | — | — | +1 | — | 30 | — | ? |
| 1 Saharan/Libyan Bn | Infantry | Sahara | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | +1 | — | 10 | — | ? |
| 2 Saharan/Libyan Bn | Infantry | Sahara | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | +1 | — | 10 | — | ? |
| Sahara Machinegun Bn | MG | Sahara | z | D | 5 | — | 5 | 2 | 7 | — | — | — | — | +1 | — | 8 | — | ? |
| Sahara Mtr Machinegun Coy | MG | Sahara | hh | D | 1 | — | 1 | 5 | 7 | — | — | — | — | +1 | — | 8+ | — | ? |
| Saharan Artillery Battery | Artillery | Sahara | mm | D | 3; 2 | 3 × 65/17 Gun; 2 × Light AA (20mm M/35 Breda) | 4 | 1; (1) | 1; (1) | 5; — | 0; 2 | —; 1 | —; — | +1 | — | 15 | 15; 15 | 1; 1 |
| Meharisiti Camel Cavalry | Camel | Sahara | yy | D | 2 | — | 5 | 1 | 1 | — | — | — | — | +1 | — | 15 | — | ? |

### Independent Italian guns through GT20

OA/counter identity source: [n158](https://archive.org/download/campaign-for-north-africa/page/n158.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 6th GaF Artillery Regt | Artillery | — | mm | D | 3 | 3 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 16th GaF Artillery Regt | Artillery | — | mm | D | 2 | 2 × 75/18 Gun-Howitzer | 4 | 1 | 0 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 22nd GaF Artillery Regt | Artillery | — | mm | D | 3 | 3 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 42nd GaF Artillery Regt | Artillery | — | mm | D | 4 | 4 × 100/17 Howitzer | 4 | 1 | 0 | 8 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| 350th GaF Artillery Regt | Artillery | — | mm | D | 2 | 2 × 105/28 Gun | 4 | 1 | 1 | 9 | 1 | — | — | −2 | — | 15 | 15 | 1 |
| 131st Artiglieri Bn | Infantry | — | mm | D | 2 | 2 × 100/17 Howitzer | 4 | 1 | 0 | 8 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 147th Artiglieri Bn | Infantry | — | mm | D | 2 | 2 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 5th Bn, 1st Artiglieri | Infantry | — | mm | D | 4 | 4 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 2nd Bn, 24th Artiglieri | Infantry | — | mm | D | 3 | 3 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 1st Bn, 1 Arty Raggruppamento | Artillery | — | mm | D | 3 | 3 × 75/27 Gun (pre-GT63) | 4 | 1 | 1 | 6 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 2nd Bn, 1 Arty Raggruppamento | Artillery | — | mm | D | 3 | 3 × 75/18 Gun-Howitzer | 4 | 1 | 0 | 6 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| 3rd Bn, 1 Arty Raggruppamento | Artillery | — | mm | D | 3 | 3 × 105/28 Gun | 4 | 1 | 1 | 9 | 1 | — | — | −1 | — | 15 | 15 | 1 |
| 4th Bn, 1 Arty Raggruppamento | Artillery | — | mm | D | 3 | 3 × 100/17 Howitzer | 4 | 1 | 0 | 8 | 0 | — | — | −1 | — | 15 | 15 | 1 |
| X Corps Artillery Regt | Artillery | — | kk | D | 4 | 4 × 100/17 Howitzer | 9+3 | 1 | 0 | 8 | 0 | — | — | −2 | — | 15 | 15 | 1 |
| XXI Corps Artillery Regt | Artillery | — | kk | D | 3; 6; 3 | 3 × 75/27 Gun (pre-GT63); 6 × 100/17 Howitzer; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; 1; (1) | 1; 0; (1) | 6; 8; — | 0; 0; 2 | —; —; 1 | —; —; — | 0 | — | 15 | 15; 15; 15 | 1; 1; 1 |
| XXII Corps Artillery Regt | Artillery | — | kk | D | 9; 3 | 9 × 100/17 Howitzer; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; (1) | 0; (1) | 8; — | 0; 2 | —; 1 | —; — | 0 | — | 15 | 15; 15 | 1; 1 |
| XXIII Corps Artillery Regt | Artillery | — | kk | D | 9; 3 | 9 × 100/17 Howitzer; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; (1) | 0; (1) | 8; — | 0; 2 | —; 1 | —; — | 0 | — | 15 | 15; 15 | 1; 1 |
| XXV Corps Artillery Regt | Artillery | — | kk | 2/9 | 9; 3 | 9 × 105/28 Gun; 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; (1) | 1; (1) | 9; — | 1; 2 | —; 1 | —; — | 0 | — | 15 | 15; 15 | 1; 1 |
| XXVI Corps Artillery Regt | Artillery | — | kk | D | 9; 3 | 9 × 75/27 Gun (pre-GT63); 3 × Light AA (20mm M/35 Breda) | 9+3 | 1; (1) | 1; (1) | 6; — | 0; 2 | —; 1 | —; — | 0 | — | 15 | 15; 15 | 1; 1 |

### Benghazi Garrison

OA/counter identity source: [n154](https://archive.org/download/campaign-for-north-africa/page/n154.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| II Libyan Coastal Defense Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| VII Coastal Defense Arty/AA Group | AA | — | tt | D | 6 | 6 × I Light AA | 6 | (1) | (1) | — | 2 | 1 | — | −3 | — | 15 | 0+ | 1 |
| XX Corps Artillery Regt | Artillery | — | ll | D | 6 | 6 × 100/17 Howitzer | 9 | 1 | 0 | 8 | 0 | — | — | −3 | — | 15 | 15 | 1 |
| VIII/II Engineer Bn | Engineer | — | bb | D | 2 | — | 2 | 5 | 7 | — | — | — | — | −3 | — | 8 | — | ? |

### Tobruk Garrison

OA/counter identity source: [n154](https://archive.org/download/campaign-for-north-africa/page/n154.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 31 GaF HQ | HQ | — | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −3 | — | 20 | — | ? |
| I/31 GaF Bn | Infantry | 31 GaF | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| II/31 GaF Bn | Infantry | 31 GaF | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| III/31 GaF Bn | Infantry | 31 GaF | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| 32 GaF HQ | HQ | — | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −3 | — | 20 | — | ? |
| I/32 GaF Bn | Infantry | 32 GaF | v | D | 6 | — | 6 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| II/32 GaF Bn | Infantry | 32 GaF | v | D | 6 | — | 6 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| III/32 GaF Bn | Infantry | 32 GaF | v | D | 6 | — | 6 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| Marine Regimental HQ | HQ | — | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −3 | — | 20 | — | ? |
| 1 Marine Bn | Infantry | Marines | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| 2 Marine Bn | Infantry | Marines | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| 3 Marine Bn | Infantry | Marines | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| XXXI Libyan Coastal Defense Bn | Infantry | — | x | D | 5 | — | 5 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| 5 Artiglieri Regt | Infantry | — | mm | D | 2 | 2 × 100/17 Howitzer | 4 | 1 | 0 | 8 | 0 | — | — | −3 | — | 15 | 15 | 1 |
| 6 Artiglieri Regt | Infantry | — | mm | D | 2 | 2 × 149mm Vichy French | 4 | 0 | 1 | 10 | 1 | — | — | −3 | — | 15 | 15 | 1 |
| 7 Artiglieri Regt | Infantry | — | mm | D | 2 | 2 × 149/13 Howitzer | 4 | 1 | 0 | 15 | 0 | — | — | −3 | — | 15 | 15 | 1 |
| 1 Tobruk Coastal Defense Arty Group | Artillery | — | pp | D | 2 | 2 × 149/13 Howitzer | 8 AA | — | — | 15 | 0 | — | — | −3 | — | 0 | 0 | 1 |
| 2 Tobruk Coastal Defense Arty Group | Artillery | — | pp | D | 6; 6 | 6 × 100/17 Howitzer; 6 × I Light AA | 8 AA | — | — | 8; — | 0; 2 | —; 1 | —; — | −3 | — | 0 | 0; 0 | 1; 1 |
| 3 Tobruk Coastal Defense Arty Group | Artillery | — | pp | D | 4; 8 | 4 × 75/18 Gun-Howitzer; 8 × I Light AA | 8 AA | — | — | 6; — | 0; 2 | —; 1 | —; — | −3 | — | 0 | 0; 0 | 1; 1 |
| 4 Tobruk Coastal Defense Arty Group | Artillery | — | pp | D | 6; 4 | 6 × 105/28 Gun; 4 × I Heavy AA | 8 AA | — | — | 9; — | 1; (5) | —; 2 | —; — | −3 | — | 0 | 0; 0 | 1; 0 |
| 5 Tobruk Coastal Defense Arty Group | Artillery | — | pp | D | 6; 2 | 6 × 149/13 Howitzer; 2 × I Heavy AA | 8 AA | — | — | 15; — | 0; (5) | —; 2 | —; — | −3 | — | 0 | 0; 0 | 1; 0 |
| Tobruk Light AA Bn | AA | — | ss | D | 8 | 8 × I Light AA | 8 | (1) | (1) | — | 2 | 1 | — | −3 | — | 15 | 0+ | 1 |
| San Giorgio | Naval | — | ? | ? | ? | — | ? | ? | ? | ? | ? | ? | ? | ? | — | ? | — | ? |

### Bardia Garrison

OA/counter identity source: [n155](https://archive.org/download/campaign-for-north-africa/page/n155.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 30th GaF HQ | HQ | — | f | D | (1) | — | (1) | 0 | (1) | — | — | — | — | −3 | — | 20 | — | ? |
| I/30 GaF Bn | Infantry | 30 GaF | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| II/30 GaF Bn | Infantry | 30 GaF | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| III/30 GaF Bn | Infantry | 30 GaF | u | D | 7 | — | 7 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| VEC Machinegun Bn | MG | — | aa | D | 3 | — | 3 | 2 | 3 | — | — | — | — | −3 | — | 8 | — | ? |
| 30 GaF Anti-tank Bn | AT | — | qq | D | 6 | 6 × 47/32 Mod. 37 | 6 | 1 | 1 | — | 4 | — | — | −3 | — | 15 | 15 | 1 |
| 8 GaF Artillery Regt | Artillery | — | ll | D | 4 | 4 × 100/17 Howitzer | 9 | 1 | 0 | 8 | 0 | — | — | −3 | — | 15 | 15 | 1 |
| 9 GaF Artillery Regt | Artillery | — | ll | D | 4; 2 | 4 × 100/17 Howitzer; 2 × 75/27 Gun (pre-GT63) | 9 | 1; 1 | 0; 1 | 8; 6 | 0; 0 | —; — | —; — | −3 | — | 15 | 15; 15 | 1; 1 |
| 10 GaF Artillery Regt | Artillery | — | ll | D | 4; 3 | 4 × 105/28 Gun; 3 × 100/17 Howitzer | 9 | 1; 1 | 1; 0 | 9; 8 | 1; 0 | —; — | —; — | −3 | — | 15 | 15; 15 | 1; 1 |
| V Coastal Defense Arty Group | Artillery | — | pp | D | 1; 1; 1 | 1 × 75/27 Gun (pre-GT63); 1 × 100/17 Howitzer; 1 × 105/28 Gun | 8 AA | — | — | 6; 8; 9 | 0; 0; 1 | —; —; — | —; —; — | −3 | — | 0 | 0; 0; 0 | 1; 1; 1 |
| XVII Anti-air Group | AA | — | ss | D | 8 | 8 × Light AA (20mm M/35 Breda) | 8 | (1) | (1) | — | 2 | 1 | — | −3 | — | 15 | 15 | 1 |

### Derna Garrison

OA/counter identity source: [n155](https://archive.org/download/campaign-for-north-africa/page/n155.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 54th Territorial Infantry Regt | Infantry | — | m | D | 10 | — | 10 | 1 | 1 | — | — | — | — | −3 | — | 10 | — | ? |
| IV Coastal Defense Arty Group | Artillery | — | pp | D | 5 | 5 × 75/18 Gun-Howitzer | 8 AA | — | — | 6 | 0 | — | — | −3 | — | 0 | 0 | 1 |
| VI Coastal Defense Arty Group | Artillery | — | pp | D | 2 | 2 × 75/18 Gun-Howitzer | 8 AA | — | — | 6 | 0 | — | — | −3 | — | 0 | 0 | 1 |
| XV Coastal Defense AA Group | AA | — | tt | D | 6 | 6 × Light AA (20mm M/35 Breda) | 6 | (1) | (1) | — | 2 | 1 | — | −3 | — | 15 | 15 | 1 |

### Giarabub Oasis Complex Garrison

OA/counter identity source: [n156](https://archive.org/download/campaign-for-north-africa/page/n156.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Giarabub Oasis Mtr MG Bn | MG | — | hh | D | 1 | — | 1 | 5 | 7 | — | — | — | — | 0 | — | 8+ | — | ? |
| Giarabub Oasis Infantry Bn | Infantry | — | gg | D | 1 | — | 1 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |
| Giarabub Oasis MG Bn | MG | — | y | D | 4 | — | 6 | 4 | 6 | — | — | — | — | 0 | — | 8 | — | ? |
| Giarabub Oasis Anti-tank Coy | AT | — | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | 0 | — | 15 | 15 | 1 |
| Giarabub Oasis Artillery Battery | Artillery | — | mm | D | 1 | 1 × 65/17 Gun | 4 | 1 | 1 | 5 | 0 | — | — | 0 | — | 15 | 15 | 1 |
| Giarabub Oasis Anti-Air Battery | AA | — | uu | D | 3 | 3 × Light AA (20mm M/35 Breda) | 3 | (1) | (1) | — | 2 | 1 | — | 0 | — | 15 | 15 | 1 |

### Minor Italian garrisons

OA/counter identity source: [n156](https://archive.org/download/campaign-for-north-africa/page/n156.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Sceferzen Oasis Garrison Bn | Infantry | — | dd | D | 1 | — | 1 | 2 | 2 | 5 | 1 | 1 | — | −3 | — | 15 | — | ? |
| Fort Maddalena Garrison Bn | Infantry | — | q | D | 2 | — | 3 | 3 | 3 | 6 | 4 | 1 | — | −3 | — | 15 | — | ? |
| EGUG Garrison Bn (el Grein) | Infantry | — | ee | D | 1 | — | 1 | 2 | 2 | — | 4 | 1 | — | −3 | — | 15 | — | ? |
| Mechili Garrison Bn | Infantry | — | r | D | 2 | — | 3 | 1 | 2 | 6 | 4 | 1 | — | −3 | — | 15 | — | ? |
| Benina AA Battery | AA | — | uu | D | 2 | 2 × Light AA (20mm M/35 Breda) | 3 | (1) | (1) | — | 2 | 1 | — | −3 | — | 15 | 15 | 1 |
| Soluch Garrison Anti-tank Coy | AT | — | rr | D | 2 | 2 × 47/32 Mod. 37 | 2 | 1 | 1 | — | 4 | — | — | −3 | — | 15 | 15 | 1 |
| Soluch Garrison Arty Regt | Artillery | — | jj | D | 12 | 12 × 100/17 Howitzer | 12 | 1 | 0 | 8 | 0 | — | — | −3 | — | 15 | 15 | 1 |

### Independent Blackshirt arrival through GT20

OA/counter identity source: [n160](https://archive.org/download/campaign-for-north-africa/page/n160.jpg).

| Unit | Type | Parent | ID | Arrives | TOE | Weapon components (same order as numeric vectors) | Max TOE | Assault off | Assault def | Barrage | Anti-armor | AA | Armor | Morale basic | Morale arrival | CPA profile | CPA weapon | Fuel rate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 140th CCNN Bn | Infantry | — | x | 3/13 | 5 | — | 5 | 1 | 1 | — | — | — | — | 0 | — | 10 | — | ? |

## Source qualifications and unresolved cells

| Issue | Preserved evidence / interpretation | Source |
|---|---|---|
| 61 Sirte, 62 Marmarica and 63 Cirene OA sheets | Absent from the printed game. Page 4 of the September 1979 errata supplies them; the rows above are from there. Marmarica has no Bersaglieri company. | [errata](https://www.spigames.net/db_pages/ERR_CampaignforNorthAfrica.pdf) |
| Central India Horse | OA row prints ID `ll`; its note describes an initially untrained motor-infantry `l` state and conversion to recce `kk`, which conflicts with the row code. Table preserves the printed `ll` row; no guessed corrected code. | [n125](https://archive.org/download/campaign-for-north-africa/page/n125.jpg) |
| French Motor Marine company | OA arrival is 3/65, but the initial scenario explicitly deploys this company. Both are retained in the arrival cell. | [n131](https://archive.org/download/campaign-for-north-africa/page/n131.jpg), [n77](https://archive.org/download/campaign-for-north-africa/page/n77.jpg) |
| 2nd Armored HQ group | 32nd Army Tank Bde HQ is a later replacement name/counter (1/51), not an extra 1/15 formation; omitted from Compass rows. | [n116](https://archive.org/download/campaign-for-north-africa/page/n116.jpg) |
| 7th Armored Support HQ | 7th Motor Bde HQ is a replacement counter at 2/68; omitted here rather than duplicating the support HQ. | [n116](https://archive.org/download/campaign-for-north-africa/page/n116.jpg) |
| 22nd Armored Brigade | OA says 3/20 but the reinforcement schedule says 3/51. Not silently treated as a Compass arrival; not included in this sample's arrival roster. | [n120](https://archive.org/download/campaign-for-north-africa/page/n120.jpg), [n113](https://archive.org/download/campaign-for-north-africa/page/n113.jpg) |
| 22nd Guards Brigade | Reinforcement schedule says 3/20; descriptive OA text says 3/21. No guessed Compass deployment or numeric morale is assigned. | [n113](https://archive.org/download/campaign-for-north-africa/page/n113.jpg), [n120](https://archive.org/download/campaign-for-north-africa/page/n120.jpg) |
| Italian 75/27 anti-armor | Weapon chart prints 2 with a footnote making it **0 before 1/63**. Compass-era numeric cells therefore use 0. | [n171](https://archive.org/download/campaign-for-north-africa/page/n171.jpg) |
| Italian heavy AA | Arrival heavy-AA points are 75/46, not 90/53. | [n169](https://archive.org/download/campaign-for-north-africa/page/n169.jpg) |
| Tank attachments | I(M) is attached to 1 CCNN; II(M) to Maletti; IX(L) to 2 Libyan; LXII(L) to 62 Marmarica; LXIII(L) to 63 Cirene. They occur once in the Libyan Tank Command roster. | [n148](https://archive.org/download/campaign-for-north-africa/page/n148.jpg), [n147](https://archive.org/download/campaign-for-north-africa/page/n147.jpg), [n149](https://archive.org/download/campaign-for-north-africa/page/n149.jpg), [n159](https://archive.org/download/campaign-for-north-africa/page/n159.jpg) |
| Italian independent tank IDs | OA publishes counts/weapons but leaves ID blank. Weapon characteristics are readable; ID/profile CPA/maximum are `?`, not borrowed from another battalion. | [n156](https://archive.org/download/campaign-for-north-africa/page/n156.jpg) |
| Coastal defense | Bardia V CD and Derna IV/VI CD artillery have CPA 0 for movement, CPA 10 for combat; assault is prohibited. Tobruk CD artillery likewise has movement CPA 0, combat CPA 10. Numeric rows use 0 weapon CPA and `—` assault, not generic mobile-gun ratings. Tobruk II, IV, V have respectively only 4, 2, 2 of their gun TOE able to barrage land targets; the full gun counts remain 6 in the roster. Tobruk anti-air TOE can be motorized independently. | [n154](https://archive.org/download/campaign-for-north-africa/page/n154.jpg), [n155](https://archive.org/download/campaign-for-north-africa/page/n155.jpg) |
| San Giorgio | Named in the Tobruk OA but no land ID, TOE, morale-specific override or characteristics row is printed. It is not assigned a fabricated land profile. | [n154](https://archive.org/download/campaign-for-north-africa/page/n154.jpg) |
| VIII/II Engineer Bn | OA prints ID `bb`, despite its engineer name. The row preserves that published ID rather than substituting `bbb`. | [n154](https://archive.org/download/campaign-for-north-africa/page/n154.jpg) |
| 3 CCNN | OA expressly has no divisional HQ; only its dispersed named elements are listed. | [n159](https://archive.org/download/campaign-for-north-africa/page/n159.jpg) |

