#!/usr/bin/env bash
# Print the league table from the memory service. The numbers come from the
# store, not from files in this repository: every finished game was posted as a
# Game node, and each player is a PLAYED edge into it.
set -euo pipefail
. "$(dirname "$0")/env.sh"
need MEMORY_URL

URL="$MEMORY_URL/v1/league"

curl -sf -m 10 "$URL" | node -e '
let body = "";
process.stdin.on("data", (c) => (body += c)).on("end", () => {
  const rows = (JSON.parse(body).rows ?? []).sort((a, b) => b.wins - a.wins || b.games - a.games);
  if (rows.length === 0) return console.log("no games recorded yet");
  const head = ["player", "model", "arm", "games", "wins", "orders", "refused", "recalls", "learned"];
  const cells = rows.map((r) => [
    r.player,
    (r.models ?? []).join(",") || "-",
    (r.modes ?? []).join(",") || "-",
    r.games,
    r.wins,
    r.orders,
    r.refused,
    `${r.blocks}/${r.recalls}`,
    r.learned,
  ]);
  const widths = head.map((h, i) => Math.max(h.length, ...cells.map((c) => String(c[i]).length)));
  const line = (row) => row.map((c, i) => String(c).padStart(widths[i])).join("  ");
  console.log(line(head));
  console.log(widths.map((w) => "-".repeat(w)).join("  "));
  for (const row of cells) console.log(line(row));
  const refused = rows.reduce((n, r) => n + r.refused, 0);
  const orders = rows.reduce((n, r) => n + r.orders, 0);
  console.log(`\n${rows.length} players, ${refused} refused of ${orders} orders (${(100 * refused / Math.max(orders, 1)).toFixed(1)}%)`);
});
'
