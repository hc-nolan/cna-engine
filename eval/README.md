# eval/

The ablation's records and its table. Everything here is git-ignored except this file and
`summary.md` (which is what the README and the submission quote).

```
eval/<arm>/game_<seed>.json     one bench run per arm, players kept across its games
eval/summary.md                 the table scripts/summarize-records.ts produces
```

Arms: `none`, `transcript`, `graph`, `both`. `pair-both/` and `pair-none/` hold the single
12-turn paired game described in the README as a smoke pair (the `none` record of that pair was
overwritten by an early run of the script before it learned to refuse; its numbers are in the
README table).

```bash
scripts/eval-arms.sh                       # every arm, 3 games x 6 turns
ARMS="none both" GAMES=2 TURNS=6 scripts/eval-arms.sh
node --experimental-strip-types scripts/summarize-records.ts eval
```
